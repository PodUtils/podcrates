# pod-relay

The client of a WebSocket-to-TCP relay of podssh's contract, for the
crates of podcrates and their binaries: which relay hosts to use and in
what order (an explicit list, or the default host and its pool, ranked
from this host), a forward session with failover from host to host, the
tokens (given, cached or minted), the roads to a relay (TLS, HTTP/2 by
RFC 8441, QUIC where UDP passes, plain HTTP/1.1 requests, cleartext last),
the forward layer of `pod-session`, the pairs of the reverse road, its node
and its operator with the end-to-end channel of `pod-e2e`, the grants used
once, the exchange of a pairing by a short code over `pod-wormhole`, and a
blocking facade for a caller with no async runtime (podvm).

The source is podssh's `crates/podssh-relay/src/` at `75a5031`
(`SOURCES`). podssh's `docs/relay.md`, `docs/reverse.md` and its
`SECURITY.md` give the contract and what the client defends against.
podnet's relay client (`src/ws_relay.rs`, `src/relay_pool.rs`,
`src/relay_reverse.rs` at `7c5f87e`) adds the capabilities that podssh's
did not have (T-026): the budget of a stream, a session as a byte stream,
the tokens of a run, and the plain mode of the reverse road.

## The context of the caller

Each call that reaches a relay takes a `Context`:

| Field | What |
| --- | --- |
| `way` | the `pod_ws::Way`: the TLS context of the binary, its dialer, its user agent |
| `proxy_of` | the proxy that the dialer takes for a host (a health check names it; QUIC goes only where there is none) |
| `resolver` | the `pod_dns::Resolver` under the dialer, where the caller has one: the addresses that carried a session go to its memory |
| `cache` | the places of the private files (`Cache`: `pod_core::files::Places` and what the variable of the cache says); `Cache::peek_all`, each cached token by its key with no token (`key_of`: the key of a file name) |
| `settings` | the `Settings` that the consumer read from its environment and its settings file; `Reads` |
| `events` | where the lines for the user go |
| (shared) | the gates of each origin, the limits of the relay in use, the races of the rank, the pool of HTTP/2 connections, what the QUIC road learned of each host, the tokens that the run minted or read: one run's, shared by each clone |

The crate reads no variable of the environment, keeps no process state,
and prints nothing.

## API

| Module | What |
| --- | --- |
| (root) | `Context`, `Settings`, `Names`, `open`, `Request`, `Opened`, `OpenError`, `Failure` (`lines`; `lines_unsaid`: less the line of each attempt that a note said), `Tried` (`host`, `error`, `noted`), `Relay`, `default_relay_host`, `RelayBudget` |
| `budget` | `RelayBudget`: `meter` (bytes and an age), `meter_for` (the budgets of the run's relay and of `Settings::session_budget`), `bytes`, `spent` |
| `stream` | `of`: a forward session as a byte stream (`pod_core::BoxedIo`); `RelayClosed` (`code`, `reason`, `class`: the `pod_ws::close::ForwardClose` of them): the relay's Close with a code other than 1000, in the `io::Error` of a read and of a write; `relay_closed(&io::Error)` finds it, also below other errors |
| `relay` | `Relay` (`name`, `url`: an IPv6 address in brackets), `RelayList`, `LiveList` (a list for a long run: it reads the pool again when the pool file changed), `parse_relay` (`[ADDR]:PORT`), `select_relays`, `parse_relay_list`, `url_host`, `forward_path`, `node_path`, `operator_path`, the budgets (`byte_budget`, `byte_budget_under`, `time_budget`, `idle_secs`), the limits of the default deployment; the user's own relay: `UNLIMITED`, `default_deployment(host)`, `own_cap(explicit, host, published)`, `adopt(ctx, explicit, relay)` (sets `pool::Limits::own`); the reverse road: `reverse_cap(ctx, relay)`, `reverse_move_bytes(cap)` |
| `pool` | `alternates`, `refresh`, `parse_pool`, `parse_limits`, `Limits` (`http_forms`: `limits.http.forms`), `same_deployment`; `signed` (the signed lists, `Keys`), `kept` (the lists kept), `members` (the relay members of a net; `members::meet`, `Meet`: the meeting points of a member, iroh and DERP, on its own host) |
| `token`, `cache` | `obtain`, `kept` (the token of the settings, the run or the cache, with no mint), `MintContext`, `Token`, `TokenError`, `token_key`, `remember`, `forget` (the tokens of a run); `Cache`, `Cached`, `valid_token` |
| `lease` | a lease of one use for one relay host, one path and one window (`docs/wire.md`, "Leases"): `mint`, `Unsigned`, `Lease` (`read`, `is_for`, `digest`), `Leases` (`verify`: the check of a relay role, each lease once), `Refused`, `Verified`, `read_file` (a client's file, read as a key), `HEADER`, `PREFIX`, `LIFE`, `SKEW`; `Settings::lease` sends it in `X-Relay-Lease` in the place of each token, to its audience alone (`TokenError::LeaseElsewhere`, `TokenError::BadLease`) |
| `access` | the service token of Cloudflare Access from variables or files, for the hosts that the user named: `service_token` (`Names`, `Given`, `AccessError`: `Config`, with the variable), `ServiceToken::headers` (for `pod_ws::Way::with_headers`), `refusal` (a 401 or 403 of the gate: `Refused`, with the variables to set or check) |
| `open`, `failover`, `failures`, `gate` | the opener (`open`; `open_on_loopback` with the feature `plain-ws`), the modes of a failover, the record of each host's faults, the gate of each origin |
| `rank`, `rank_list`, `rank_auto`, `rates` | the rank of the hosts, the order of the default list, the rank in a session's background (`Races`; `Figures` keeps the lazy open `open_p50_ms` and the medians `client_leg_ms` and `target_leg_ms` of the rounds (`Round`: the connect and TLS and the first byte of a session to the target, the upgrade of a lazy one), `Basis` and `Entry::basis` name the figure of the order; `rank_auto::{legs_due, with_round}` give a round to each host that opened, `TARGET_PROBES` for each run, T-3695; `Rank` keeps an `Entry` for each target, `HOLDS` and `MOST_TARGETS` bound them, `Rank::for_target` gives the own entry or the last one with `Order::Other`, T-3696); the delivered rate of each host (`stream::of_measured`, `rates::order`), an order in shadow (T-814) |
| `h2_road`, `quic_road`, `http_road`, `cleartext`, `forward_layer` | the roads to a relay; `http_road`: `Form` (`Split`, `Serial`, `One`; `name`, `parse`), `Forms`, `client::{open, open_layer, Road (dial, dial_alpn, with_forms, in_run), Opened}`, `OPEN_LAYER`, `ONE_LAYER`, `layer_route`; `forward_layer`: `Dialer` (`link`, `link_or_road`, `over_road`, `with_road_form`, `by_road`), `Link` (`Ws`, `Road`), `carry`, `carry_or_road`, `Missed::Road`; `way_refusal::upgrade_refused`, `conn::{Dial, DialAlpn, Dialed, ALPN_OFFER, H2}`, `one::{Learned, MARK_WAIT}` (`Context::http_road_learned`) |
| `health`, `addresses`, `keyed` | `/health` of a host; the addresses that carried a session; a request that the relay asks this client's key to sign |
| `pair::nets` (feature `pair`) | the nets of a public relay (`docs/relay-nets.md`): `put` gives a list that its owner signed, and `Member` has `get` (`Got::Same`, `Newer`, `Older` or `Gone`, each list checked by the owner's key), `pair` for the node of the member, and `leg` to the node of another one by its key; `pair_near` is `pair` with a wish for the place. `Drawn::refused` (`pair::leg`) gives the words of a refused token of one leg: too old by the clock of this host, or the causes that the answer to a new draw tells apart. `NetError::retry` says whether the same request can work later. `offered` reads `/relays.json`. |
| `pair` (feature `pair`) | `PairContext`, `create`, `create_near` (with a `LocationHint`, "The place of a pair"), `status`, `stop`, `revoke`, `halt`, `rotate`, the stores of a pair and of an operator's part, `newest` (the stored pair with the most time left, or the next one), `Pair::for_node` (a node's part of the name and the node token that its user gives, call C130); `Pair::once` and `OperatorPart::once` (the relay said that the connect token takes one upgrade; the stores and the operator's file keep the mark, and a `403` of such a token names a spent token); `Pair::layered`, `OperatorPart::layered`, `OperatorPart::token_text`, `read_token_text` and `LAYER_MARK` ("The sign of the resumable layer") |
| `reverse` (feature `pair`) | `run` (the node), `NodeConfig`, `NodeState`, `Handler`, `TcpHandler`, `UdpHandler`, `local::{Target, LocalHandler}`, `channel` and `ChannelHandler` (each session to a service of the process, T-150), `Layered` (`beside`: the same far end for a node socket at one relay more), `several::{Several, Config, Place, Session, Legs}` (an operator's sessions over the node's pairs at several relays; `Several::replace`, a new pair for the sessions that run), `several::leg` (one leg to one relay, for a caller with its own order: `open`, `Leg`), `Step` and `Steps` (`Settings::steps`: a node that is up or down, by what (`By`), and each renewal, as values), `Settings::yields` (a node that lost its name before asks for no replacement), `E2e`, `routes::Routes`, `operator` (`OperatorLimits::eof_idle`, `EOF_IDLE`; a drop of the future of `exchange`, as an abort of its task, closes the socket and the local stream at once), `serve`, `Settings` (`half_close`, `drain`, `lost_hold`), `HALF_CLOSE_IDLE`, `DRAIN`, `FIRST_CONFLICT`, `LOST_HOLD`, `held_line`, `wire::{Wire, Door, Carrier}`, the codecs; `closes::pending` (the relay's Close behind a failed ping, read for `closes::LOOK_WAIT`, 1 s, and `closes::LOOK_BYTES`, 4 MiB of payload, at most) |
| `cover` (feature `cover`) | `request_and_verify`: `POST /v1/delegate` on an authenticated TLS connection to a covered relay, and the credential of its answer checked by `pod_cover::delegate`; `exporter`, the TLS exporter that the credential binds; `connect`, the session of a covered relay: the credential of the caller's subject key, then the upgrade on the same connection with the credential in `X-Cover-Credential`, and `CoverError` |
| `grant` (feature `grant`) | `Cert`, `Door`, `Revoked` (`read`, `check`), `Extension`, `Mint` (`sign`, `sign_with` for a stock sshd; `sign_by` and `unsigned` with a CA of any type), `Issuer`, `Detached`, `ForeignCert`, `ToSign`, `EcdsaP256` (feature `grant-ecdsa`), `Spent`, `parse_public`; `bearer` (`Bearer` with `read` and `to_bytes`, `Bearers`, `Unsigned`, `Refused`, `Verified`, `mint`, `jti`, `is_bearer`, `MAGIC`, `LEN`, `LIFE`, `SKEW`, `SEEN`) |
| (lines) | a line that shows an `io::Error` has its words by `pod_core::text::io_words`, with no ` (os error N)`; the source chain of a `Failure` is not changed (T-1421, T-1422) |
| `code` (feature `code`) | `exchange` (what the ends say), `run` (`give`, `take`, `give_with`, `take_with`, `Ends`, `Waits`; where no mailbox answers, the ntfy servers of `Ends::ntfy` (at `Ends::pace`) after the event `relay.code.ntfy` (`NTFY_WORDS`, T-554; first, before the mailboxes, where `Ends::upgrade_refused` says that the caller's probe found the WebSocket upgrade refused, after the words `UPGRADE_REFUSED`), the Nostr relays of `Ends::relays` after the event `relay.code.nostr` (`NOSTR_WORDS`, T-550), the WebTorrent trackers of `Ends::trackers` after the event `relay.code.tracker` (`TRACKER_WORDS`, T-551), then the MQTT brokers of `Ends::brokers` after the event `relay.code.broker` (`BROKER_WORDS`, T-277), the last three in the order of podssh's ruling Q77), `LIFETIME` |
| `blocking` (feature `blocking`) | `Client`, `Config`, `NodeOptions` (`say`: the node's lines, call C131), `Say`, `Operator`, `Forward` (a write waits for the window of an upload, `pod_ws::taken`, also on one thread with no reader; where a proxy takes the header `X-Relay-Taken` away, the window starts at the first read), `Local`, `BlockingHandler`, `NodeChannel`, `OperatorChannel`, `Stopper` |
| `failure` | the stage and the class of each error |
| `fuzzing` (feature `fuzzing`) | the readers of the wire for `fuzz/` |

### Failures

Each error converts to a `pod_core::Failure`. A failed connection keeps the
stage and the class of `pod-ws`; an answer of the relay is at the stage
`Relay`:

| Error | Class |
| --- | --- |
| `OpenError::Offline` | `Policy` |
| `OpenError::Deadline` | `Timeout` |
| `OpenError::Held` | `TempFail` |
| `TokenError::BadEnvironment` (a given token that is no token) | `Usage` |
| `TokenError::RateLimited` | `TempFail` |
| `TokenError::NotIssued` | `Unsupported` |
| `TokenError::Failed` | `Unavailable` |
| `PairError::Forbidden` (a `403` of a pair's token, with the relay's words and the mark `once`), `PairError::NotMade` (a `403` of `/v1/pair`) | `Refused` |
| `PairError::ShortLived` | `Revoked` |
| `PairError::BadAnswer` | `Protocol` |
| `PairError::BadLabel` | `Usage` |
| `PairError::Store` | `Config` (stage `Host`) |
| `PairError::File { path, why }` (a file that the caller named: `read_file`, `read_operator_file`; `why` does not name the path) | `Config` (stage `Host`) |
| `HealthError::Answer` | `Protocol` |

`open::Failure` is classed by its last attempt.

### Events

| Kind | Level | When |
| --- | --- | --- |
| `reverse.spares` | info | a node's relay keeps sessions readied ahead, or not (once for each change) |
| `reverse.closed` | warn | the relay closed a node's session with a reason (one each `SAY_EVERY`) |

The opener's notes (`open`'s `notes`), a node's lines (`NodeConfig::say`,
and `NodeOptions::say` of the facade) and a UDP handler's lines
(`UdpHandler::say`) are callbacks of the caller, as in podssh. A node says
`online` at each socket that the relay took; each other line comes after a
try that gave no socket (call C132) or after the end of one, with the next
try. The opener's notes are `Send`
(`&mut (dyn FnMut(&str) + Send)`, also for
`forward_layer::client::Dialer::link`), so that an open runs in a spawned
task of a runtime of more than one thread (podnet's edge leg and its
dialers).

### The place of a pair

The maker of a pair can wish for a part of the world: `pair::create_near`,
`pair::once::create_by`, `pair::nets::Member::pair_near`, and
`Client::pair_near` of the facade take a `LocationHint`. With none, the request
has no field, as before.

- `LocationHint::parse` (also `FromStr`, for a flag of a command line) takes a
  word of 1 to 16 letters `a` to `z`. `pair::place::KNOWN` has the nine names of
  Cloudflare, and `is_known` says whether a hint is one of them, for a warning.
  The type is no closed list, so that a tenth name needs no new release.
- The relay ignores a name that it does not know. A relay that refuses the
  wish with `400` (`podrelay` 0.98.0) is asked again with no wish.
- `Pair::location_hint` is the hint that the relay applied, and
  `Pair::edge_colo` the edge that answered. Both are `None` at a relay that says
  neither, as `podrelay`. They prove nothing, and nobody can read the real place.
- The store keeps both. An older version ignores them, and a file of an
  older version reads as `None`. A renewal keeps the place.

### The sign of the resumable layer

A pair can say that its node serves the resumable layer of `pod-session`.
The relay does not carry this sign: its answer to `/v1/pair` leaves
`Pair::layered` at `None`, and the crate does not choose the layer by it.
The caller does both:

1. The caller that makes the pair sets `Pair::layered` before it stores the
   pair or gives the operator's part away.
2. The operator's side reads `OperatorPart::layered` and speaks the layer
   for `Some(true)` only. `None` is "not stated".

| The part goes by | The sign | An older version |
| --- | --- | --- |
| the store, the operator's file | the field `layered`, not written for `None` | ignores the field; its own files read as `None` |
| a code (`exchange::Offer`) | the same field in the sealed offer | ignores the field; its own offers read as `None` |
| the text of the connect token | `layer1+TOKEN` for `Some(true)`, else the bare token | sends the whole text, and the relay refuses it with `403` |

`OperatorPart::token_text` gives the text, and `read_token_text` gives the
bare token and the sign: `None` for a bare token, so `Some(false)` is lost
in the text. An unknown mark (`layer2+...`) is an error, and no error holds
a part of the text. The relays make a token of `[0-9a-z]` or of hex digits:
no token has a `+`.

An operator of an older version that takes the part by a file or by a code
has no refusal: it opens a plain session on the node with the layer, and
gets bytes that are not of its target.

The facade (`blocking`) has no layer of its own. `Client::pair` gives a
`Pair` whose sign the caller sets, and `Client::run_node` keeps it.
`Operator::new` takes the bare token: read a text with `read_token_text`
first.

### The plain mode of the reverse road

podnet's reverse mode is the same wire as podssh's (`/v1/node/NAME`, ids
of 32 lowercase hex characters, the JSON control frames), with no
resumable layer and no end-to-end channel. It is a mode of the same API,
set by the caller, with podssh's behaviour by default:

| Part | podssh (the default) | podnet's plain mode |
| --- | --- | --- |
| a node's handler | `TcpHandler`, `Layered`, `E2e` | `LocalHandler` of a `local::Target` (`host:port`, `tcp://host:port`, `[IPv6]:port`, `unix:/path`); `ChannelHandler` of `reverse::channel(depth)`: a pipe for each session, its other end with the session's id to a service of the process (PodUtils/podnet@T-083) |
| the end of a local side's writes | `Settings::half_close: None`: the session ends at once | `Some(HALF_CLOSE_IDLE)`: the operator's last bytes still go; the session ends after 2 s with none |
| the end of an operator's input | `OperatorLimits::eof_idle: None`: a Close at once (or as `node_ends` says) | `Some(EOF_IDLE)`: no Close; the node's bytes still come; the Close after 15 s with none |
| the next pair at the expiry | the caller's `RepairHook` | the caller's loop over `pair::newest(cache, Some(&ending))` after a `stop` at the end of the pair (call C103) |

For each caller: the relay's close of a session gives the bytes that wait
for its local side `Settings::drain` (`DRAIN`, 10 s), then the node drops
them and the local side; a second `open` of a live id is no new session;
a `401` to a node's upgrade ends the node as a `403` does. After a loss,
a relay that answers `409` for the node's own socket for longer than
`Settings::lost_hold` (`LOST_HOLD`, 60 s) ends the node with
`Exit::NameInUse` and the one line of `held_line`: the relay did not
drop the socket, and an operator's connection reaches it and stops. A new
pair or another relay of the pool serves; podssh's wait of `rejoin` is
`lost_hold: Settings::default().rejoin`.

### The older socket of a node, and the renewal of its pair

A relay takes one node socket for a name. A node whose link was lost with no
Close joins again with `/v1/node/NAME?replace=1`: the relay closes the older
socket `1001 node replaced` and takes the new one at once, and the operators
get `1011 node disconnected`. A relay that does not know the ask answers
`409`, and the node waits as before. A `429` is waited for (`Retry-After`,
`ConnectError::retry_after`).

The node pings its relay each `Settings::ping_every` and takes a link with no
frame for `Settings::pings_allowed` intervals for a dead one, also before the
first Pong. At a relay that never answered a ping, each such link makes the
next wait 4 times longer, and the node says so in one line.

A node that was replaced says so in one line, asks for no replacement again
and waits for the name as after a `409`: `Settings::first_conflict`, then
`Exit::NameInUse`. So two programs with one pair end with one of them.

A node whose token is refused ends with `Exit::Forbidden(words)`: the refusal,
and how the socket before it ended. So a machine that its net removed ends
with `relay close 1008: not a member of the net` in the words.

A node that runs renews its pair by itself (`POST /v1/renew/NAME`) at half of
the life of the pair, up to a tenth of the wait sooner, with the stop token,
or with the node token where the pair has no stop token. After a failure it
tries again after 1 min, then less and less often, at least once in 90 min. It
says one line at the first failure, and one line with the end of the pair at a
relay that renews no pair (`404`, `405`) or refuses (`403`). `NodeConfig::pair`
has the new end when the node ends. An operator hears nothing and needs
nothing.

| Setting of `reverse::Settings` | Default | What |
| --- | --- | --- |
| `replace` | `false` | an older socket of the name is this node's own, also at the start: for a service that holds the lock of its pair file |
| `renew` | `true` | the node renews its pair |
| `pair_file` | `None` | the file of `pair::read_file`, which gets each new end; the file of `NodeConfig::label` gets it too |

### The HTTP road

`http_road` carries a forward session over plain requests of HTTP/1.1
(the module's documentation gives the wire). `http_road::client` is the
client; `http_road::window` is the receiver's side of the batches up and
the refusals, which the role's server takes (podssh's `serve::http_road`
now, `pod-relay-serve` later). The wire holds these invariants, each with
its test:

| # | Invariant | Where | Test |
| --- | --- | --- | --- |
| 1 | `seq` grows by one in each direction and is never used again | client, `window::Up` | `window` |
| 2 | the role forgets bytes down only after the client's offset passed them | the role (podssh) | podssh `http_road` |
| 3 | the role's windows have a bound: 8 batches up, 2 MiB down | `window::Up::new`, the role | `window` |
| 4 | a `204` is a whole answer | client, the role | `answer`, podssh `http_road` |
| 5 | the batch and the wait come from the role's open and the measured path | `Tuning` | `http_road` |
| 6 | a batch stored before, sent again, gets the same acknowledgement (`204`, `X-Seq`), never silence | `window::Up::store`, client | `window`, `http_road_acks` (plant `relay-t476-duplicate-not-acknowledged`) |
| 7 | the acknowledgement goes after the batch is in the window; a full window is the refusal `full`; the client's offset down names only bytes that the caller's pipe holds, or the serial form's channel to it | `window::Up::store`, client | `window`, `http_road_acks` |
| 8 | a refusal names its reason in `X-Refuse`: `full`, `unknown session`, `not allowed`; the client stops at once for the last two | `window::Refusal`, client | `http_road_acks` |
| 9 | the last batch up carries `total=BYTES`; the target's end carries `X-Total`; a count that differs fails the session | `window::Up::store`, client | `window`, `http_road_acks` |
| 10 | each batch is held by (session, `seq`), and a batch sent again carries the key and the body of its first send; the road keeps no retry log on disk | `window::Up`, client | `http_road_acks` |

Changes of the wire for T-476 (PodUtils/podssh#221), which the role's
server must make at the take of this version:

- The answer that stores a batch, first or again, carries `X-Seq: N`. The
  client fails a session whose acknowledgement names no batch or another.
- A refusal of the role carries `X-Refuse: REASON`.
- Each refusal of the ssh role, on each road, carries `X-Relay-Answer: relay`
  (`pod_ws::client::ANSWER_HEADER`): the client keeps it as
  `ConnectError::Refused { relay: true, .. }`, never a proxy's page.
- The last batch carries `total=BYTES` beside `fin=1`; a total that
  differs from the bytes stored ends the session `1002 count mismatch`.
- The `410` of `1000` carries `X-Total: BYTES`, the bytes down of the
  session. The client fails a `1000` with no count, or with a count that
  differs from its offset.

A link of the resumable layer on the road (PodUtils/podssh#287), which the
role's server serves at the take of the version that has it:

- `POST /v1/http/open-layer/HOST/PORT` and `POST
  /v1/http/one-layer/HOST/PORT` (`OPEN_LAYER`, `ONE_LAYER`;
  `layer_route` names them, `route` gives `None`, so a role with no such
  road answers `404`): the target is checked as `/v1/layer/` checks it,
  with the token of the forward road, and the session's bytes are one link
  of the role's layer, a new session or a resume. The rest of the session
  is as the road's.
- The client: `forward_layer::Dialer::link_or_road` and `carry_or_road`
  take the road for a link once the way refused the upgrade of a link of
  the session (`way_refusal::upgrade_refused`), and each later link goes on
  it, each a new session of the road. `link` and `carry` stay the upgrade
  alone. `tests/http_road_layer.rs` runs a session over each form against
  a stand-in role whose far end keeps the sessions, through a cut of the
  road.

The test of the ask, `tests/http_road_acks.rs`, runs the client against a
stand-in role in memory (`tests/http_road_stand_in/`) on a paused clock: a
stand-in that drops each third acknowledgement after the batch is stored
ends a session of 20 MiB each way, in each form, with equal digests and
one resend at most for each lost acknowledgement.

The serial form writes the bytes down to the caller from a task of its
own, by a channel of 4 answers (4 MiB at most). While the channel is full,
no exchange goes, and each batch up goes alone by `up` on the same
connection: the client never stops reading the caller's bytes up, so a
caller that reads no more until its bytes up went (SSH's window
adjustments, PodUtils/podssh#222) does not deadlock. The role's server
takes `up` and `x` in one session. The test, `tests/http_road_flow.rs`,
ends a session of 20 MiB each way with such a caller, in each form (plant
`relay-t477-serial-writes-down`).

When the caller drops its stream before the session's end, the split and
serial forms send one `POST /v1/http/s/ID/close` with the session's key,
within `client::LIMIT` (20 s), and the end is `1000 client closed` (T-478).
The role then frees the session, its target and its windows at once, not
at its idle limit. The test, `tests/http_road_gone.rs` (2 tests), drops
the caller's stream after 512 KiB of 4 MiB down, in each form; the
stand-in records one close within the bound (plants
`relay-t478-serial-no-close`, `relay-t478-split-no-close`).

The one-POST form (T-559, PodUtils/podssh#239) carries the session on one
connection: `POST /v1/http/one/HOST/PORT` of HTTP/1.1 with
`Transfer-Encoding: chunked` both ways. Each write of the caller goes up
as a chunk; the caller's end is the last chunk, TCP's half-close to the
target. The answer's first bytes are the mark `podssh-http-one 1`; its
last chunk is the target's end (`1000 target closed`), or with the
trailer `X-Close: CODE REASON` the end that it names (a planned stop of a
middleware: `1012 relay restarting`; `answer::Body::trailer`), and an
answer that ends with no last chunk fails the session. With no form asked, the client
takes the form first where `Road::forms` names `one` or is not known, and
the run did not learn that the host's way holds it. When no mark comes
within `MARK_WAIT` (2 s) after the request's head, or the host serves no
such form, the client takes the split form, and `Road::learned` keeps that
for the host; `Road::in_run(&ctx)` makes it the run's. `Form::One` asked
alone fails there with words that name the mark. The drop of the
connection ends the session at the role, so the form needs no `close`.
The connection of the form offers `h2` and `http/1.1` by ALPN
(`Road::dial_alpn`, T-560, PodUtils/podssh#241, call C358): where the host
chooses `h2`, the form is one stream of HTTP/2, as podssh's role serves it
since its commit `44bdf8a`: DATA up and down with no chunks, the request's
`END_STREAM` the caller's end, the answer's the target's, a reset a cut.
Where the host chooses `http/1.1` or nothing, the form goes on the same
connection over HTTP/1.1; a role that asks for HTTP/1.1 on the stream
(`HTTP_1_1_REQUIRED`) gets the form again on a connection that offers no
ALPN. The other forms offer no ALPN. `tests/http_road_one.rs` (5 tests)
runs it against the stand-in role, straight, through a hop that streams
and through a hop that holds a body in chunks to its end
(`tests/http_road_stand_in/hop.rs`); the plants
`relay-t559-mark-unbounded`, `relay-t559-held-forgotten`,
`relay-t559-no-last-chunk` and `relay-t559-cut-is-an-end`.
`tests/http_road_one_h2.rs` (6 tests) runs `Road::tls` against a stand-in
of TLS on the loopback whose HTTP/2 is h2's own server: 4 MiB each way on
one stream, a reset as a cut, a host that chooses `http/1.1`, a role that
asks for HTTP/1.1, a refusal of `403` with its words, and the split form
after 2 s with no mark on the stream; the plants
`relay-t560-no-h2-offer`, `relay-t560-reset-is-an-end` and
`relay-t560-http1-not-asked-again`.

## A CA that is not Ed25519

A stock sshd takes a certificate that an ECDSA or an RSA CA signed, when
its `TrustedUserCAKeys` names that CA (PodUtils/podssh#357, ask 4). The key
of the certificate stays Ed25519 (`ssh-ed25519-cert-v01@openssh.com`); the
key of the CA and its signature are of any type that OpenSSH takes for a CA.

| Step | Call |
| --- | --- |
| A CA of ECDSA P-256 in memory | `mint.sign_by(&EcdsaP256::from_scalar(&scalar)?, &extensions)` (feature `grant-ecdsa`; RFC 6979) |
| An RSA CA, or a CA of another signer | `mint.sign_by(&Detached::new(key_blob, \|data\| sign(data)), &extensions)`: the closure gives the SSH blob of the signature (`rsa-sha2-512`, `rsa-sha2-256`, ...) |
| A CA in an agent, which answers later | `let to_sign = mint.unsigned(&key_blob, &extensions)?;` the agent signs `to_sign.data()`; `to_sign.finish(&signature)?` |
| An Ed25519 CA | `sign_with` gives a `Cert`; `sign_by` of the same `Identity` gives the same bytes as a `ForeignCert` |
| Read and check | `ForeignCert::from_text`, `from_blob`, `signed_by_issuer()`: Ed25519, ECDSA P-256 (`grant-ecdsa`), RSA (`grant-rsa`); another type is `Err` |

The refusals: a key that is not a key of a CA (`ssh-dss`), and a signature
that the type of the key does not give (`ssh-rsa` of SHA-1 for an RSA CA,
as OpenSSH refuses it). A grant stays a `Cert`: its issuer is Ed25519.
`tests/grant_ca.rs` reads the certificates of `ssh-keygen -s` with an
ECDSA and an RSA CA, compares the bytes that the CA signs with those of a
second writer, and runs `ssh-keygen -L` on a certificate of the ECDSA CA.

## The life of a grant

`Door::longest` is the longest window of a grant that the node takes:
`grant::LONGEST` (30 days), or a value of the caller. It bounds the time from
the start of the window to its end, and also the time from now to its end, as
the issuer writes the start. Each has the skew of the other checks
(`SKEW_SECS`), for an issuer whose clock is ahead. A grant past it is refused in the words of each other refusal, and the
node's event says why. A bearer has its own bound: `LIFE` (30 s) and `SKEW`
(10 s), so its end is 40 s from now at most. Each check of a time uses the
clock of the node: a clock that is set back gives life again to grants and
bearers that had ended. Keep the clock of a node right.

## Bearers

`grant::bearer` (feature `grant`, PodUtils/podssh#355) is the other form of
a grant: a token that a key of the user's identity file signs, so that a
person with no key file on the host gets in. It rides in the operator's
proof as a grant does, and it names the binding of its channel
(`pod_e2e::Binding`), so a copy is worthless on each other channel.
`docs/wire.md`, section 6, gives its 221 bytes.

| Step | Call |
| --- | --- |
| The operator makes one | `pod_e2e::ends::operator_bound`, whose `mint` calls `bearer::mint(signer, holder, &binding, now, nonce)` with a key file, or `Unsigned::new(..)`, `Unsigned::message()` to the agent, then `Unsigned::signed(signature)`; `holder` is the operator's own key, the nonce is fresh |
| The node tells it from a certificate | `is_bearer(blob)`: a certificate starts with a zero byte |
| The node checks it | one `Bearers` for each node; in its `Redeem`: `bearers.verify(blob, ends::binding().as_ref(), peer, signers, now)`, `signers` the keys that the user's identity file lists; give the `Verified` to `ends::Redemption::bearer` (the `Redeemed` of a grant to `ends::Redemption::grant`), so that the node knows the issuer by which the open session stays |

`Bearers::verify` checks, in this order, and refuses with one class of
`Refused` (its `name()` in parentheses) at the first that fails: a binding
came with it (`unbound`), the form (`form`), the holder is the key that the
channel proved (`holder`), `signers` takes the signer (`signer`), the
Ed25519 signature (`signature`), `exp` after `iat` by at most `LIFE` (30 s)
(`life`), `iat` at most `SKEW` (10 s) after now (`early`), now before `exp`
and the skew (`expired`), the `jti` against the binding, compared in
constant time (`binding`), and the record of each `jti` until `exp` and the
skew (`replayed`; `full` when it holds `SEEN` (16384) live entries). The
record is in memory: a channel does not outlive its process, and a bearer
of another channel fails `binding`. A resume of the layer runs no new
handshake and no new check. No text and no `Debug` output of a bearer or a
refusal holds the nonce, the `jti`, the signature or the binding.

## The layer under the cap of a relay

| What the client knows | Forward road, `Offer::fit_at` | Reverse road, `relay::reverse_move_bytes` |
| --- | --- | --- |
| No cap (9007199254740991 or more), at a relay that it trusts | no move for bytes | 0: no move for bytes |
| A cap | three quarters of the cap | the same |
| Nothing | 48 MiB | 48 MiB |

The two roads have a cap each. `relay::reverse_cap` gives the cap that the
relay published as `limits.max_reverse_session_bytes`, from the kept offer or
the cached pool. It never takes `limits.max_session_bytes` in its place. The
move for the age, at 11 h, stays at each relay.

A relay with a cap in `limits.max_session_bytes` ends a link at that cap
with `1009 session byte cap`. `forward_layer::Offer::fit(settings)` puts
the settings of `pod-session` under it: the move at three quarters of the
cap (`Offer::move_bytes`) and a window of an eighth of it
(`Offer::window`), so the bytes that a new link sends again first fit
under the cap too (T-909, T-953). The far end that the role of the relay
runs takes the same window from the cap of the relay
(`forward_layer::offer::window_under`). From the byte that passes the mark of
a move until the old link stops, the client holds the old link
(`pod_session::pump::Hold`), also when a slow timer wakes the task of the
move late (T-962): it takes no new
bytes of the application and acknowledges no new bytes of the far end, so
the far end sends its window at most. The old link then carries seven
eighths of the cap and the records in flight at most (T-958).
`tests/layer_cap.rs` moves a session at the rate of a loopback, with a
handshake of 30 ms for each new link, and no link meets the cap.

## The window of the reverse road

A relay ends a session past the bytes that it holds for a slow receiver. It
publishes them as `limits.reverse_queue_bytes`, and `relay::reverse_queue`
gives them from the kept offer or the cached pool. Nothing here reads the
document for this alone: a program that wants the larger window calls
`forward_layer::offer::ask` and `forward_layer::kept::keep_now` one time a day.

`relay::reverse_window(queue, cap)` gives the window of a link: three quarters
of the queue, 6 MiB at most, and an eighth of a known cap of the bytes at most.
With nothing published it is 768 KiB. Each end keeps the window of what it
sends:

| End | Where the window comes from |
| --- | --- |
| The operator | `Place::queue_bytes`, else `relay::reverse_queue`. A session over relays that hold different amounts takes the smallest one, and a relay that published nothing counts as 1 MiB |
| The node | `reverse::run` gives `Handler::window` at each socket, or `Layered::within`. Each relay has its own handler, so each one has its own window |

* The window is the most. Over 768 KiB, the bytes in flight follow the path
  under it (`pod-session`, "The window follows the path"). `Settings::paced`
  turns that off.
* A session that moves to a new link over the same relay keeps the pace of the
  old one. `Several` moves for bytes only where a relay has a cap, or where
  nobody knows it: `Place::byte_cap`, else the kept offer or the cached pool
  (`relay::reverse_cap`).
* The two ends do not have to agree. An operator of before sends 768 KiB to a
  node that sends 6 MiB, and the other way round. A node holds 8 MiB for a
  target that reads slowly, so it takes the largest window of an operator.
* A window of the caller's own (`Settings::window` that is not the road's)
  stays.
* The relay ends a session of a slow operator with `1011 relay backpressure`.
  The node then opens each new link with 768 KiB for 60 s
  (`reverse::layered::CROWDED`), which each relay holds.
* The node is one receiver: all operators together share its queue. `podrelay`
  waits for room there. The default relay closes the slowest operator past
  its queue, and the node stays. A
  program that sends on N sessions at once to one node there calls
  `Several::sharing(N)`: each session gets a part of N of the window. Two
  programs that do not know of each other need a change of the layer or of
  the relay (T-4526).

## A session over several relays

A pair is of one relay. A node that must live on the loss of a relay makes
a pair at each of two, and runs `reverse::run` for each one: the first
with a `Layered` handler, the second with its `Layered::beside`, which has
the same sessions. The operator gives the part of each pair, with the byte
cap of its relay where it is known, to one `reverse::several::Several`.
`Several::start` opens one `Session` for each stream, on the first relay
that reaches the node, and `Session::carry` takes each new leg to the next
relay after a loss. `docs/relay-limits.md`, section 4, gives the steps, and
what the client sees at each event. The tests are
`crates/pod-relay-serve/tests/ssh_reverse_relays.rs` and
`crates/pod-relay-serve/tests/ssh_reverse_silent.rs`.

A session that also goes over roads of another kind, as DERP, takes a road
for each relay from `pod-ways` (feature `relay`) in place of a `Several`.

## The user's own relay

A relay is the user's own when the user named its host (`--relay-host`,
`PODSSH_RELAY`) and the host is not of the default deployment
(`relay::own_cap(explicit, host, published)`, `relay::default_deployment`).
`relay::adopt(ctx, explicit, relay)` reads the cap of the kept offer of
that host and sets `pool::Limits::own`; each open of a session sets it to
`false` again. At the user's own relay, a cap above the cap of the default
deployment raises the byte budget: the cap less the margin of the default
deployment (4 MiB), or three quarters of the cap where that is more.
`relay::UNLIMITED` (`u64::MAX`) gives no budget. Each other relay keeps
the rule of the default deployment: a larger cap never raises the budget.
`Offer::fit_at(settings, own)` moves a link of the layer at three quarters
of such a cap (192 MiB under 256 MiB), within `move_under`, and moves no
link under `UNLIMITED`; `Offer::fit` is `fit_at(settings, false)`.
`Offer::role` tells a document of podssh's relay role (the member
`forward`) from one of a relay of the contract.

## The links of the resumable layer over HTTP/2

Each `forward_layer::Dialer` holds its own `Context` for one session
(T-686, PodUtils/podssh#262, call C666). The first link of the session
takes a place on a connection of HTTP/2 that the pool keeps, as each
session does. Each next link (a spare beside a silent link, a resume
after a loss, a move) takes only a connection that is newer than each
connection that a link of the session rode: a new one, or one that
another session opened after it. A connection that went silent holds a
new stream as it holds the old one, until its TCP recovers.
`tests/layer_h2_spare.rs` holds each byte of the first TCP connection
through a stand-in proxy: the spare opens a second TCP connection, and
the session resumes within 3 s and the scaled work; the plant
`relay-t686-spare-on-pooled-connection`.

## Features

| Feature | What |
| --- | --- |
| `pair` | the pairs and the reverse road |
| `blocking` | the blocking facade (with `pair`) |
| `code` | the exchange of a pairing by code (with `pair`; `pod-wormhole`) |
| `grant` | the grants used once, and the bearers bound to one channel |
| `grant-ecdsa` | a CA of ECDSA P-256 for a certificate (`grant::EcdsaP256`, `p256`), and the check of its signature in `ForeignCert` |
| `grant-rsa` | the check of the signature of an RSA CA (`rsa-sha2-256`, `rsa-sha2-512`) in `ForeignCert`, by the public key alone (`rsa`); an RSA CA signs through `grant::Detached` |
| `quic` | the QUIC road (`pod-quic`, noq); under ECH its hello is sealed with the list that a TCP road read, else QUIC is held back with one note of the kind `quic_road::dial::HELD` for each host (`dial::offered` gives an `Offer { port, sealed }`) |
| `cover` | the client's side of a covered relay's credential (`pod-cover`, tokio-rustls) |
| `plain-ws` | plain `ws://` to a stand-in relay on the loopback, for the tests of an embedder: `http://` and `ws://` in `parse_relay`, the forward opener's `open_on_loopback`, the reverse road's `Wire::PlainLoopback`, the facade's `forward_on_loopback`; a binary that takes a relay on the loopback turns it on, as podnet does (call C101); a host off the loopback stays refused |
| `fuzzing` | the readers of the wire for `fuzz/`; no consumer turns it on |

## Settings

Each variable of podssh is a field of `Settings`; the consumer keeps the
variable, reads it once, and gives its text. `Names` holds the names that
the words of the crate cite (`Names::podssh()` gives podssh's; the
default names are neutral).

| podssh | `Settings` |
| --- | --- |
| `PODSSH_RELAY_TOKEN` | `token` |
| `--lease-file PATH` (PodUtils/podssh@T-722; the text of `lease::read_file`) | `lease` |
| `PODSSH_OFFLINE` | `offline` |
| `PODSSH_RELAY_KEYS`; the settings file's `RelayKeys` and the net's relay members' keys | `keys`; `keys_by_settings` |
| the net's relay members (`pool::members::set_by_net`) | `members` |
| `PODSSH_RELAY_RANK`; the settings file's `RelayRank no` and `RelayRank auto` | `rank`; `rank_by_file`, `rank_auto_by_file` |
| `PODSSH_RELAY_RANK_PACE` | `rank_pace` |
| `PODSSH_H2`, `PODSSH_QUIC`, `PODSSH_CLEARTEXT` | `h2`, `quic`, `cleartext` |
| `PODSSH_CACHE_DIR` | `Context::cache` (`Cache::new(places, chosen)`) |
| `PODSSH_SESSION_BUDGET` (podnet: `PODNET_RELAY_SESSION_BUDGET`, `--relay-budget`) | `session_budget`, parsed by `Settings::session_budget_from(text)`: a size in bytes with an optional unit (`k`, `m`, `g`, `t`, powers of 1024: `64MiB`), 1 MiB at least; `Settings::session_budget_check(flag, text)` gives the one line of a refusal, which names the flag. `relay::byte_budget(ctx, None)`, `RelayBudget::meter_for` and the edge leg of `pod-cloudflare` read it; it lowers the budget and never raises it. A text that `byte_budget(ctx, env)` takes as `env` comes before the field |
| (none) | `reads`: which reads of `/relays.json` the crate makes by itself, `Reads::Always` (the default), `Reads::AfterMint` (the pool of the default list after a mint, as v0.93.0) or `Reads::Never`. The page of `settings::Reads` has the cost of each one and the other connections that no call names |
| `PODSSH_RELAY`, `PODSSH_RELAY_FAILOVER` | the caller's own: `select_relays(flag, env, pool)` and `failover::Mode::from_setting(value, &names.failover)` take their text |
| `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` | the caller's dialer in `Context::way`, and `Context::proxy_of` |
| `PODSSH_RELAY_ADDR` | the pins of the caller's resolver |

## Parity

### podssh

Against podssh `crates/podssh-relay` at `75a5031`:

| Capability of podssh | Here |
| --- | --- |
| `relay.rs`, `open.rs`, `failover.rs`, `failures.rs`, `rank*.rs`, `token.rs`, `health.rs`, `keyed.rs` | [x] |
| `pool.rs`, `pool/` | [x] `pool`; the keys and the members of the process are `Settings` |
| `gate.rs` (`gate::process()`, a process global) | [x] `Context::gates` |
| `pool::set_in_use`, `pool::in_use` (a process global) | [x] `Context::set_in_use`, `Context::in_use` |
| `rank_auto::racing` (process atomics) | [x] `rank_auto::Races` in the `Context` |
| `addresses.rs` (`install` into podssh's process resolver) | [x] the memory of `Context::resolver` |
| `cache.rs`: the token entries | [x] `cache`; its files are `pod_core::files` |
| `h2_road.rs` over podssh-ws's process `POOL` | [x] `Context::h2_pool` |
| `quic_road/` (a process memory of each host's UDP) | [x] in the `Context` |
| `cleartext.rs`, `http_road/`, `forward_layer/` | [x] |
| `pair.rs`, `pair/` | [x] |
| `code/exchange.rs`, `code/run.rs` | [x] `code`; the AppID, the name and the way are the caller's `pod_wormhole::Config` |
| `grant/` | [x] |
| `reverse/`: `node::set_upgrading`, `legs` (`ROTATES`), `spares` (`SAY`, `SAID`) | [x] `reverse::NodeState` in `Settings::node` |
| `reverse/wire.rs`: `serve::reverse::carrier::Door` | [x] the trait `reverse::wire::Door` (`Carrier::of`) |
| `reverse/tcp.rs`: the dial of the environment's proxy | [x] the caller's `pod_proxy::Dialer` (`TcpHandler::dialer`, `Routes::dialer`) |
| `reverse/udp.rs`: podssh's process resolver | [x] `UdpHandler::resolve` |
| `reverse/layered.rs`: the budget's lines to podssh's sink | [x] `Layered::telling`; the same sink takes the line of each resume (`session.resume` of `pod-session`), which names its relay session |
| `blocking/` | [x] `blocking`; `Config::new(ctx)` |
| `tls_groups.rs` | stays in podssh: it gives `pod-tls` the file of its cache |
| the tests of these files | [x] 370 of 380 with their names; 7 of the cache's places are `pod-core`'s, 3 of magic-wormhole's Python peer `pod-wormhole`'s |
| `tests/session_relay_resume.rs`, `relay_serve_*.rs`, `reverse_carrier.rs`, `reverse_restart.rs`, `http_road.rs` | wait for `pod-relay-serve`: they run the relay role |

### podnet

Against podnet `src/ws_relay.rs`, `src/relay_pool.rs`, `src/relay_reverse.rs`
(with `relay_reverse/pairfile.rs` and `relay_reverse/session.rs`) and
`tests/relay_reverse.rs` at `7c5f87e`, which podnet holds to fixes
(PodUtils/podnet#449); its `main` has no change of them after it. A test
in italics has podnet's name.

| podnet | Here | Test |
| --- | --- | --- |
| `RELAY_VARIABLE`, `TOKEN_VARIABLE`, `CONNECT_TOKEN_VARIABLE`, `Relay::from_env` | podnet's own: `Settings::token`, `select_relays(flag, env, pool)` | `the_flag_beats_the_environment_and_lists_are_kept_as_given` |
| `RELAY`, `set`, `active` (a process global) | none: the caller holds its `RelayList` and its `Context` | |
| `SESSION_BYTES`, `SESSION_AGE`, `MINT_MARGIN`, `MAX_MESSAGE` | `relay::SESSION_BYTE_BUDGET`, `SESSION_TIME_BUDGET`, `cache::MIN_REMAINING_MS`, `pod_ws::Limits::RELAY` | `each_budget_is_under_its_cap` |
| `RelayBudget::{meter, meter_with, spent}` | [x] `RelayBudget::{meter_for, meter, spent}` | *`a_relay_budget_is_spent_at_its_bytes_or_its_age`*, `the_budget_of_a_run_goes_under_the_limits_of_its_relay` |
| `Host::parse`, `Relay::new` of a list, `Relay::single`, `urls`, `host`, `port`, `url` | `relay::parse_relay`, `parse_relay_list`, `RelayList` | `relay_spellings_from_the_relays_documents_are_accepted` |
| `Host::parse` of `https://[IPv6]:port` (podnet issue 273), `Host::url`, `authority_host` | [x] `relay::parse_relay`: `[ADDR]` and `[ADDR]:PORT`, the address kept in its canonical form; `Relay::name`, `Relay::url` and the cache write it in brackets; a bare address stays refused (call C80) | *`relay_urls`*, *`an_ipv6_relay_host_keeps_its_port`*, `an_ipv6_relay_has_one_name_in_brackets` |
| `Host::parse` of `http://` or `ws://` to a loopback relay, and `Relay::connect` over it (podnet's tests) | [x] with the feature `plain-ws`: `parse_relay` takes it for a host on the loopback, and `open::open_on_loopback` opens the session, with the failover and the token of the settings, and no mint (calls C81, C82) | *`bytes_go_through_a_local_relay`*, `a_relay_off_the_loopback_is_refused_before_any_connection`, `the_plain_wire_takes_a_given_token_and_mints_none` |
| a list of hosts of one deployment only, as one token goes to each | a token for each deployment (`token::token_key`): a list may name more than one (call C76) | `token_key_is_one_for_each_deployment` |
| the alternates of one host (`relay_pool::alternates_of`): the cached pool, else the seed | `pool::alternates`; the default host with them is `select_relays(None, ..)`; a named host of another deployment takes none (call C76) | *`the_alternates_come_from_the_cache_else_the_seed`*, `the_default_relay_comes_first_then_pool_alternates` |
| `Relay::token`: the fixed token, the minted one in memory, the cache file, a new mint; a refused one minted again once | [x] `token::obtain` with the tokens of the run (`remember`, `forget`), and `open`'s mint after a `403` | `a_token_of_the_run_is_taken_again_with_no_file_of_the_cache`, `a_refused_token_of_the_run_is_forgotten`, `a_token_of_the_run_with_little_time_left_is_not_taken` |
| `Relay::mint`, `mint_at`: each host in turn; `429` and `503` stop | `token::mint` at each host's attempt, one deployment at a time (`MintGate`); a `429` moves to the next host (call C76) | `one_mint_at_a_time_for_each_deployment` |
| `Relay::refresh_pool` after a mint | `open`'s refresh of the pool after a mint (`pool::refresh`) | `a_relays_json_pool_is_read_in_order_and_filtered` |
| `Relay::connect`: the race of the hosts (`HOST_STAGGER`), the stop of the hosts after a refusal of the deployment | `open::open` with `failover::Mode` (`STAGGER`) and `OpenError::another_host_may_help` | `tests/failover.rs`, `errors_every_host_would_repeat_stop_the_failover` |
| `Relay::connect` of an IPv6 target: refused (the relay has no IPv6 egress) | podnet's own; the crate gives the relay's words (`relay::ipv6_note`) | `ipv6_note_only_for_an_ipv6_target_that_the_relay_closed_at_once` |
| `Relay::connect` as a byte stream (`ws::bridge` over a pipe, `PIPE_BUFFER`) | [x] `stream::of(opened.session)`, `stream::PIPE` | `a_session_carries_a_byte_stream_both_ways` |
| `refusal`, `Refusal`, `HostError`, `MintError` | `OpenError::{another_host_may_help, lines}`, `is_policy_refusal`, `TokenError` | `errors_every_host_would_repeat_stop_the_failover` |
| `websocket`, `post_json`, `websocket_at` | `pod_ws::client::{connect, https_with_token}`, `keyed::post`, `reverse::wire` | |
| `same_deployment`, `valid_host` | [x] `pool::same_deployment`: an IP address of the primary, and a host with an empty label, are no host of its deployment now | *`hosts_of_one_deployment`* |
| `parse_pool`, `seed`, `default_host`, `MAX_ALTERNATES`, `STALE_AFTER`, `MAX_BODY` | `pool::parse_pool`, `seed`, `relay::default_relay_host`, `MAX_ALTERNATES`, `STALE_AFTER_MS`, `MAX_BODY` | `a_relays_json_pool_is_read_in_order_and_filtered` |
| `read_private_checked`, `read_private`, `write_private`, `safe_name`, `MAX_FILE`, the files of the pool and of a token in the state directory | `pod_core::files` and the caller's `Cache` (`Cache::none()` keeps no file); the forms of the files are pod-relay's | `tests/cache.rs` |
| `Pair`, `check_name`, `pair`, `stop`, `pairs_dir` | `pair::Pair`, `relay::check_node_name`, `pair::create` (a `409` asked again once), `pair::stop`, the caller's `Cache` | `tests/pair.rs`, `node_names_cannot_bend_the_path` |
| `Target`, its `parse`, `connect` and `Display` | [x] `reverse::local::{Target, LocalHandler, connect}`; a refusal names the target | *`targets_and_names`*, *`a_session_to_a_closed_port_is_refused_with_the_reason`* |
| `node`: a lost socket again with a backoff; `node_close`; `401` and `403` stop | `reverse::run`, `after_close`; [x] a `401` ends the node as a `403` | `a_socket_that_served_is_taken_again_at_once_once_each_10_s`, `a_node_whose_token_is_refused_with_401_stops` |
| `node_once`: the gate of each session (`Gate`), an `open` of an open id ignored | `serve` and `sessions::Sessions`; [x] a second `open` of a live id is ignored | `a_second_open_of_a_live_session_is_no_new_session` |
| `session`: a local side that does not read ends its own session | `serve`'s queue of each session (`Handler::queue_bytes`) | `a_local_side_that_does_not_read_ends_its_session_and_not_the_others` |
| `session` after the relay's `close`: the task stops, also in a write (podnet T-194) | [x] `Settings::drain` | *`a_relay_close_ends_a_session_whose_target_does_not_read`* |
| `session`'s half close (`HALF_CLOSE_IDLE`, podnet T-196) | [x] `Settings::half_close`, `HALF_CLOSE_IDLE` | *`a_half_closing_target_gets_the_whole_input`* |
| `connect` (the operator), `EOF_IDLE` (podnet issue 109); a close other than 1000 after the input is a failure | [x] `operator::run` with `OperatorLimits::eof_idle`, `EOF_IDLE`; `Outcome::is_success` | *`the_answer_comes_back_after_the_input_ends`*, *`a_close_with_an_error_code_after_the_input_ends_is_an_error`* |
| `load` with no name (the pair with the most time left), `next_pair`, `run_node`'s next stored pair | [x] `pair::newest`, and podnet's loop over it (call C103) | `the_newest_pair_and_the_next_one` |
| `save`, `load`, `read` of `NAME.json` in a private directory, with the reason of a refused file | `pair::store`, `load` (`pair-LABEL.json`), `read_file` (the reason) | `tests/pair.rs` |
| `WARN_BEFORE`, `left_words`, `expiry_line`, `warn_expiry`, `node_ready`, `instances_of_pair` | stay in podnet: its lines and its instances, as podssh's `node_expiry.rs` stays in podssh-cli (call C74) | |
| `close_hint` | `pod_ws::close_hint` | |
| `tests/relay_reverse/fake.rs`, a fake relay of the reverse road (tokio-tungstenite) | the relays that the tests here script over a pipe, and podssh's `tests/stand_in/` over the loopback; podnet's own tests keep its fake until the trial | `tests/reverse_plain.rs` |
| *`two_sessions_at_the_same_time_through_one_node`*, *`a_dropped_node_socket_is_opened_again`*, *`a_local_side_that_does_not_read_stops_no_other_session`*, *`a_session_ends_after_the_idle_time_when_the_input_ended`* | the tests of `serve`, of `run` and of the operator here | `two_sessions_carry_their_own_bytes_both_ways`, `a_local_side_that_does_not_read_ends_its_session_and_not_the_others`, `the_answer_comes_back_after_the_input_ends` |
| *`a_wrong_connect_token_is_a_config_error`*, *`a_named_node_ends_at_the_expiry`*, *`a_node_takes_the_next_pair_at_the_expiry`*, `relay_stop_checks_the_pair_before_it_stops_an_instance`, `serve_via_relay_answers_through_the_relay`, `git_serve_via_relay_gives_the_ssh_server` | stay in podnet: its exit codes, its CLI and its glue (the trial) | |

## Adoption map

### podssh

| Old | New |
| --- | --- |
| `podssh-relay/src/{relay,open,pool,failover,failures,gate,rank,rank_auto,rank_list,token,health,addresses,keyed,h2_road,cleartext}.rs` and `pool/`, `forward_layer/`, `pair/`, `grant/`, `reverse/`, `http_road/`, `quic_road/`, `blocking/` | `pod_relay::*`, the same module names |
| `podssh_ws::ProxyChoice` and `podssh_ws::WsClientConfig { proxy }` | a `pod_relay::Context` (with podssh's way of `podssh_ws::client::way`) and `pod_ws::WsClientConfig { way, limits }` |
| `token::MintContext { relay, trust, proxy, timeout }` | `MintContext { ctx, relay, trust, timeout }` |
| `open::Request { relays, .. }` | `Request { ctx, relays, .. }` |
| `pair::PairContext { relay, trust, proxy, timeout }` | `PairContext { ctx, relay, trust, timeout }` |
| `reverse::NodeConfig { proxy, .. }`, `OperatorConfig { proxy, .. }` | `{ ctx, .. }` |
| `reverse::node::set_upgrading(on)`, `stopping_words()` | `settings.node.set_upgrading(on)`, `stopping_words(&node)` |
| `reverse::legs::{heard, rotates, offers}()` | the same with `&NodeState` |
| `reverse::spares::tell(say)` | `NodeState::new(events)`: the event `reverse.spares` |
| `pod_session::budget::say` of a close's line | the event `reverse.closed` of `NodeState::events` |
| `reverse::Layered::new` with podssh's `budget::told()` | `Layered::telling(.., budget::told())` |
| `reverse::TcpHandler { .. }`, `routes::Routes { .. }` | with `dialer: podssh_ws::dial::dialer(&proxy, false)` |
| `reverse::UdpHandler::new(host, port, timeout)` | `UdpHandler::new(host, port, timeout, resolve::resolver())` |
| `reverse::wire::Wire::Carrier(serve::reverse::carrier::Door)` | `Wire::Carrier(Carrier::of(door))`, with podssh's role's `impl Door` |
| `code::run::Ends { mailboxes, trust, proxy, say }` | `Ends { mailboxes, config: code::config(&trust, &proxy, say) }` (podssh's `code/mod.rs` stays) |
| `gate::process()` | `ctx.gates()` |
| `pool::{set_in_use, in_use}` | `ctx.set_in_use`, `ctx.in_use` |
| `pool::signed::set_by_settings(keys)` | `Settings::keys_by_settings` |
| `pool::members::set_by_net(members)` | `Settings::members` |
| `rank_list::set_by_settings(on)`, `rank_auto::set_by_settings(auto)` | `Settings::rank_by_file`, `Settings::rank_auto_by_file` |
| `rank_auto::{racing, calm, unless_a_race, a_race_runs}` | `rank_auto::racing(ctx.races())`, `ctx.races().calm()` and the others |
| `addresses::install()`, `carried(host, peer)`, `failed(host)` | the same with `&ctx` (the resolver of `podssh_ws::resolve::resolver()` in `ctx.resolver`) |
| `cache::{load, store_noted, remove, chosen}` of a token | `ctx.cache.{load, store_noted, remove, chosen}` |
| `cache::{load_file, store_file, candidate_dirs, read_dirs}` of the other files | `Cache::{load_file, store_file, dirs, read_dirs}`, or `pod_core::files` |
| `relay::byte_budget(env)` | `relay::byte_budget(&ctx, env)` |
| `relay::RELAY_ENV`, `open::OFFLINE_ENV`, `token::TOKEN_ENV`, `cleartext::CLEARTEXT_ENV`, `quic_road::QUIC_ENV`, `h2_road::H2_ENV`, `rank_list::ENV`, `rank_auto::PACE_ENV`, `pool::signed::KEYS_ENV`, `failover::MODE_ENV` | podssh's own constants; `Settings` holds their values, `Names::podssh()` their names |
| `http_road::USER_AGENT` | the way's user agent (`Road::tls(&way, ..)`) |
| `tls_groups.rs`, `cache/`, `code/mod.rs`, `session/`, `e2e/`, `identity.rs` | stay in podssh as its glue |
| the tests of the files above | `tests/` here |
| the plants of these files | scripts/plants/relay-* here, where their test is here |

The glue of podssh (T-025, PodUtils/podssh#206): podssh-relay keeps each
module name of the cut as glue over this crate: one `Context` of the process (`podssh_relay::context::{process, of}`),
each variable read at each call, and a wrapper of the old signature for each
free function. A struct literal of the CLI takes `ctx` in place of `proxy`;
a node takes `podssh_relay::reverse::settings()`, whose `NodeState` is the
process's, so that its upgrade, its rotations and its lines reach podssh: a
node with `Settings::default()` says no line.

### podnet

The glue of podnet (tag `v0.30.0`, T-026) keeps podnet's module names as
glue (`ws_relay`, `relay_reverse`) with one `Context` of the
process (`ws_relay::context()`), and removes `relay_pool.rs` and
`relay_reverse/session.rs`.

| Old | New |
| --- | --- |
| `ws_relay::{set, active}` (a process global) | kept in podnet (call C102); its `Relay` holds a `RelayList`, its wire and the `Context` of the process |
| `ws_relay::Relay::new(url, token)`, `from_env`, `single` | `relay::select_relays(Some(url), env, &[])` (the default host alone: `select_relays(None, None, &pool::alternates(&ctx.cache, host))`), `Settings::token` from `PODNET_RELAY_TOKEN`; `https://[ADDR]:PORT` too, and `http://127.0.0.1:PORT` of a test with the feature `plain-ws` |
| `Relay::connect(target, timeout)` | `open(&Request { ctx, relays, path: &relay::forward_path(host, port)?, .. }, notes)`, then `stream::of(opened.session)`; for an `http://` relay of a test, `open::open_on_loopback` with the same `Request`; an IPv6 target stays refused in podnet |
| `ws_relay::RelayBudget::{meter, meter_with}`, `SESSION_BYTES`, `SESSION_AGE` | `RelayBudget::{meter_for, meter}`, `relay::SESSION_BYTE_BUDGET`, `SESSION_TIME_BUDGET` |
| `relay_pool::{load_token, store_token, load_pool, store_pool}` and the state directory (`PODNET_STATE_DIR`, `none`) | the caller's `Cache` (`Cache::in_dirs`, `Cache::none()`): the token and the pool files of this crate; podnet's old files are not read (one more mint and one read of the pool) |
| `relay_pool::{same_deployment, parse_pool, alternates_of, seed, default_host}` | `pool::{same_deployment, parse_pool, alternates, seed}`, `relay::default_relay_host` |
| `relay_pool::{read_private_checked, read_private, write_private}` | `pod_core::files` |
| `relay_reverse::Pair` | `pair::Pair` (its tokens are read by `node_token()`, `connect_token()`, `stop_token()`; `expires_ms`; `relay` is a `Relay`) |
| `relay_reverse::{pair, stop}` | `pair::{create, stop}` with a `PairContext` |
| `relay_reverse::{save, load}`, `pairs_dir` | `pair::{store, newest, remove}` over a `Cache` of podnet's `relay` directory (`pair-NAME.json`; the old `NAME.json` is not read, call C111); `pair::read_file` gives the reason of a refused file, and podnet reads the `relay` text of the file for the wire (call C103) |
| `relay_reverse::Target`, `node(relay, pair, target)` | `reverse::local::Target`, `reverse::run(&mut NodeConfig { .. settings: Settings { half_close: Some(HALF_CLOSE_IDLE), ..Settings::default() } }, Arc::new(LocalHandler { .. }), stop)` |
| `relay_reverse::run_node(follow, pair, target)` | `reverse::run` with a `stop` at the pair's end, then podnet's loop over `pair::newest(cache, Some(&ending))` (call C103); the expiry lines stay in podnet |
| `relay_reverse::connect(relay, name, token, input, output)`, `EOF_IDLE` | `reverse::operator::run(&OperatorConfig { limits: OperatorLimits { eof_idle: Some(EOF_IDLE), .. }, .. }, io)`; `Outcome::is_success` |
| `relay_reverse::{node_ready, instances_of_pair, WARN_BEFORE, expiry_line}`, `CONNECT_TOKEN_VARIABLE` | stay in podnet |

### podvm

The blocking facade: `pod_relay::blocking::Client::new(Config::new(ctx))`
with podvm's `Context` (its way out, its cache, its settings; T-326,
PodUtils/podvm#285, tag `v0.32.0`). podvm's module `mux` is the glue (calls
C130 to C134):

| Old | New |
| --- | --- |
| `podvm-ssh/src/ws.rs` (the framing and the upgrade), `ws/handshake.rs` | the facade's legs; the fake relay of podvm's tests keeps its own server over `pod_ws::frame` |
| `podvm-ssh/src/tls.rs` (`TlsConfig`, `Tls::connect`) | a `pod_tls::Context` with podvm's host bundles in the way of `mux::context()` |
| `mux::dial_ws` (the proxy of the environment, the write bound, TLS, the upgrade) | `pod_ws::Way` over `pod_proxy::Dialer` with `ProxyChoice::FromEnvironment`; `Config { wire, timeout: 10 s }` |
| `mux::{Control, parse_control, emit_control, read_hello, split_node_frame, backoff_secs}` | the crate's codecs, its `hello` as a hint, and its backoff |
| `mux::run_node` (one thread, a server for each session) | `Client::run_node` with `Pair::for_node`, a `BlockingHandler` that starts the server on a socketpair (`Local::new` and `on_finish`), `NodeChannel::Off` and `NodeOptions::say` |
| `mux::run_operator(cfg, &mut dyn Stream)` | `Client::run_operator` with `OperatorLimits { ready_limit, close_limit: 10 s }`, `OperatorChannel::Off`, stdin and stdout |
| `mux::{validate_name, validate_token}` | `relay::check_node_name`, `cache::valid_token` |

## Tests

`cargo test -p pod-relay --all-features`: the unit tests of each module
(the hosts and their order, the pool and its signed lists, the gates on a
paused clock, the record of failures, the rank, the tokens and their keys,
the roads' choices, the codecs and the close table of the reverse road, the
grants, the exchange of a code, the classes of the failures, the budget of
a stream, a session as a byte stream, the tokens of a run, podnet's
targets, the newest pair of the store), and the
integration tests over loopback stand-ins: the blocking facade with a
stand-in relay, the reverse road (its node, its operator, its framing, its
fair queue, its layer, its spares, its window, its dialect, podnet's plain
mode), the
end-to-end channel over the layered road, a node's routes and shares, the
grants, the pairing by code at a stand-in mailbox, at a stand-in ntfy
server before a stand-in Nostr relay (the plant
`relay-code-ntfy-after-relays`) and before a mailbox where the upgrade is
refused (the plant `relay-code-ntfy-not-first`), at a stand-in Nostr
relay before a stand-in broker (the plant `relay-code-nostr-after-brokers`;
the giver's last word that the relay answered before the close, the plant
`relay-code-nostr-last-word-lost`),
at a stand-in WebTorrent tracker before a stand-in broker (the plant
`relay-code-trackers-after-brokers`), and at the broker after a mailbox, a
relay or a tracker with no giver, the limits of a pool's
body, the failover, the forward opener over plain `ws://` to a stand-in
relay (podnet's `bytes_go_through_a_local_relay`), the HTTP road against a
stand-in role in memory (its invariants 6 to 10, and the one-POST form
through a hop that streams and one that holds a body), and the one-POST
form over HTTP/2 against a stand-in of TLS with `h2`. The tests that reach the live relay, the public
mailboxes or the public Nostr relays are `#[ignore]` (21): `pair_code_live`
pairs by a code at each public mailbox, and at each public Nostr relay
after a mailbox that nobody serves. `live.yml` runs `pair_code_live` each
Thursday, and one of the others by hand (its input `relay`; `until` for
`reverse_drops_live`). It runs `pair_code` each day against
magic-wormhole's own mailbox server (`POD_WORMHOLE_TEST_SERVER=required`).

## Sources

`SOURCES` lists each imported file with its blob.
