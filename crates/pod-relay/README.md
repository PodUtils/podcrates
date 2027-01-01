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

## Open a forward stream

Run on Tokio. Give the context your dialer and cache. Use a relay list
from `relay::select_relays`. The host below is the target of the tunnel.

```no_run
use pod_relay::{Context, OpenedStream, Request, failover::Mode, open_stream, relay};
use pod_ws::Trust;

async fn connect(
    ctx: &Context, relays: &relay::RelayList, trust: &Trust, host: &str, port: u16,
) -> Result<OpenedStream, String> {
    let path = relay::forward_path(host, port)?;
    let target = format!("{host}:{port}");
    let req = Request {
        ctx, relays, path: &path, trust, target: &target,
        rounds: 1, failover: Mode::default(),
    };
    open_stream(&req, &mut |line| eprintln!("{line}")).await
        .map_err(|failure| failure.lines_unsaid(&target).join("\n"))
}
```

Use `OpenedStream::io` for the application protocol. Check `cleartext`
before use if you require TLS to the relay. Protect the application
stream separately. The callback prints attempts as they fail.
`lines_unsaid` gives the remaining diagnostics.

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
| `pair` (feature `pair`) | `PairContext`, `create`, `create_near` (with a `LocationHint`, "The place of a pair"), `status`, `stop`, `revoke`, `halt`, `rotate`, the stores of a pair and of an operator's part, `newest` (the stored pair with the most time left, or the next one), `Pair::for_node` (a node's part of the name and the node token that its user gives, call C130); `Pair::once` and `OperatorPart::once` (the relay said that the connect token takes one upgrade; the stores and the operator's file keep the mark, and a `403` of such a token names a spent token); `Pair::layered`, `OperatorPart::layered`, `OperatorPart::token_text`, `read_token_text` and `LAYER_MARK` ("The sign of the resumable layer"); `parse_operator_part` (a part from its text), `given::{write_node_file, read_node_file, parse_node_part}` (the node's part alone, in a file or as text) |
| `pair::label` (feature `pair`) | the labelled pairs of an owner at a `podrelay` ("Labels" of `docs/wire.md`): `owner_token` (a new one, a renewal, or the end of each one of before), `OwnerToken` (`read_file`, `write_file`), `create` with an `Asking` (a label, an end that no renewal moves), `labels`, `list`, `revoke`, `offered`. A relay that ignores the label gives `PairError::NoLabels`, and its pair is stopped; a refused token is `PairError::OwnerRefused` |
| `reverse` (feature `pair`) | `run` (the node), `NodeConfig`, `NodeState`, `Handler`, `TcpHandler`, `UdpHandler`, `local::{Target, LocalHandler}`, `channel` and `ChannelHandler` (each session to a service of the process, T-150), `Layered` (`beside`: the same far end for a node socket at one relay more), `several::{Several, Config, Place, Session, Legs}` (an operator's sessions over the node's pairs at several relays; `Several::replace`, a new pair for the sessions that run; `Several::wait_for_replacement`; `Several::start_beside(settings, &mut Early)`, which reads the application while the leg opens and sends its first line of SSH with the opening), `several::node::Node` (`serve`: the node's pair at each relay), `several::leg` (one leg to one relay, for a caller with its own order: `open`, `Leg`), `Step` and `Steps` (`Settings::steps`: a node that is up or down, by what (`By`), and each renewal, as values), `Settings::yields` (a node that lost its name before asks for no replacement), `E2e`, `routes::Routes`, `operator` (`OperatorLimits::eof_idle`, `EOF_IDLE`; a drop of the future of `exchange`, as an abort of its task, closes the socket and the local stream at once), `serve`, `Settings` (`half_close`, `drain`, `lost_hold`), `HALF_CLOSE_IDLE`, `DRAIN`, `FIRST_CONFLICT`, `LOST_HOLD`, `held_line`, `wire::{Wire, Door, Carrier}`, the codecs; `closes::pending` (the relay's Close behind a failed ping, read for `closes::LOOK_WAIT`, 1 s, and `closes::LOOK_BYTES`, 4 MiB of payload, at most) |
| `cover` (feature `cover`) | `request_and_verify`: `POST /v1/delegate` on an authenticated TLS connection to a covered relay, and the credential of its answer checked by `pod_cover::delegate`; `exporter`, the TLS exporter that the credential binds; `connect`, the session of a covered relay: the credential of the caller's subject key, then the upgrade on the same connection with the credential in `X-Cover-Credential`, and `CoverError` |
| `grant` (feature `grant`) | `Cert`, `Door`, `Revoked` (`read`, `check`), `Extension`, `Mint` (`sign`, `sign_with` for a stock sshd; `sign_by` and `unsigned` with a CA of any type), `Issuer`, `Detached`, `ForeignCert`, `ToSign`, `EcdsaP256` (feature `grant-ecdsa`), `Spent`, `parse_public`; `bearer` (`Bearer` with `read` and `to_bytes`, `Bearers`, `Unsigned`, `Refused`, `Verified`, `mint`, `jti`, `is_bearer`, `MAGIC`, `LEN`, `LIFE`, `SKEW`, `SEEN`) |
| (lines) | a line that shows an `io::Error` has its words by `pod_core::text::io_words`, with no ` (os error N)`; the source chain of a `Failure` is not changed (T-1421, T-1422) |
| `code` (feature `code`) | `exchange` (what the ends say), `run` (`give`, `take`, `give_with`, `take_with`, `Ends`, `Waits`; where no mailbox answers, the ntfy servers of `Ends::ntfy` (at `Ends::pace`) after the event `relay.code.ntfy` (`NTFY_WORDS`, T-554; first, before the mailboxes, where `Ends::upgrade_refused` says that the caller's probe found the WebSocket upgrade refused, after the words `UPGRADE_REFUSED`), the Nostr relays of `Ends::relays` after the event `relay.code.nostr` (`NOSTR_WORDS`, T-550), the WebTorrent trackers of `Ends::trackers` after the event `relay.code.tracker` (`TRACKER_WORDS`, T-551), then the MQTT brokers of `Ends::brokers` after the event `relay.code.broker` (`BROKER_WORDS`, T-277), the last three in the order of podssh's ruling Q77), `LIFETIME` |
| `blocking` (feature `blocking`) | `Client`, `Config`, `NodeOptions` (`say`: the node's lines, call C131), `Say`, `Operator`, `Forward` (a write waits for the window of an upload, `pod_ws::taken`, also on one thread with no reader; where a proxy takes the header `X-Relay-Taken` away, the window starts at the first read), `Local`, `BlockingHandler`, `NodeChannel`, `OperatorChannel`, `Stopper` |
| `failure` | the stage and the class of each error; `quiet(stage, class)`, the words of a failure with no host, no path and no token |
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
| `relay.limit` | info | a leg of a session of `Several` met a relay's limit of bytes, of time or of sessions of a node, and the client tries a new leg |
| `reverse.pair` | warn | a relay gave `several::node::Node` no pair, and the node tries again |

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

See [the plain mode of the reverse road](REFERENCE.md#the-plain-mode-of-the-reverse-road).

### The older socket of a node, and the renewal of its pair

A relay takes one node socket for a name. Unless `Settings::yields` is true,
a node that lost its link without a Close joins again with `/v1/node/NAME?replace=1`: the relay closes the older
socket `1001 node replaced` and takes the new one at once, and the operators
get `1011 node disconnected`. A relay that does not know the ask answers
`409`, and the node waits as before. A `429` is waited for (`Retry-After`,
`ConnectError::retry_after`).

The node pings its relay each `Settings::ping_every` and takes a link with no
frame for `Settings::pings_allowed` intervals for a dead one, also before the
first Pong. At a relay that never answered a ping, each such link makes the
next wait 4 times longer, and the node says so in one line.

A node that was replaced stops asking for replacement. It says so in one line and waits for the name as after a `409`: `Settings::first_conflict`, then
`Exit::NameInUse`. So two programs with one pair end with one of them.

A node whose pair the owner stopped ends with `Exit::PairStopped`, and its pair
stored under `NodeConfig::label` goes: at the Close `1001 operator stopped reverse
relay`, at the `403 reverse: pair stopped` to its upgrade, and at the same answer
to a renewal (`reverse::stopped::is_stopped`, `PairError::is_stopped`).

A node whose token is refused in other words ends with `Exit::Forbidden(words)`: the refusal,
and how the socket before it ended. So a machine that its net removed ends
with `relay close 1008: not a member of the net` in the words.

By default the node sends `POST /v1/renew/NAME` when half the life
of the pair remains. It can send up to a tenth of the wait early.
It uses the stop token first. If that token is absent or forbidden,
it uses the node token. If renewal is unavailable or forbidden, the
node waits 6 hours before it tries again. For other failures the base
wait starts at 1 minute and doubles up to 1 hour. The node adds jitter
and accounts for the time left and any rate limit. It waits at least
5 seconds. The callback gets each result, even when the log suppresses
a repeated message. `NodeConfig::pair`
has the new end when the node ends. An operator hears nothing and needs
nothing.

| Setting of `reverse::Settings` | Default | What |
| --- | --- | --- |
| `replace` | `false` | an older socket of the name is this node's own, also at the start: for a service that holds the lock of its pair file |
| `yields` | `false` | Disable replacement on reconnect when true. |
| `steps` | `Steps::default()` | Report state and renewal changes to an optional callback. |
| `renew` | `true` | the node renews its pair |
| `pair_file` | `None` | the file of `pair::read_file`, which gets each new end; the file of `NodeConfig::label` gets it too |

### The HTTP road

Use `http_road::client` when a proxy refuses a WebSocket upgrade.
See [HTTP requests and flow control](REFERENCE.md#the-http-road).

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

Call `Offer::fit` for a forward link. Use `Offer::fit_at(settings, true)`
only for a relay that you trust. For a reverse link, pass the reverse
cap to `relay::reverse_move_bytes`. It uses the trusted rule and treats
zero as an unknown cap.

| Published cap | Forward, ordinary | Forward, trusted or reverse |
| --- | --- | --- |
| Unknown | 48 MiB | 48 MiB |
| Finite | Three quarters of the cap, at most 48 MiB | Three quarters of the cap |
| Unlimited (at least 9007199254740991) | 48 MiB | No move for bytes |

For a finite cap, the forward window is at most an eighth of the cap.
A smaller user window stays. The move threshold also falls to
`pod_session::resume::move_under` if that gives a smaller value.
If no move fits, the threshold stays. The relay can close the link
before a move. Use `Settings::under_cap` on the session settings to
check for this case.

Use `relay::reverse_cap` for `limits.max_reverse_session_bytes` from
the saved offer or cached pool. The forward cap is a separate value.
The default move for age is 11 hours.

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
  under it (`pod-session`, "The window follows the path"). Set `Settings::paced`
  to false to turn that off.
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

Enable `pair`. For your own order, use `reverse::several::leg`.
Reject a single-use token with `asked_once` before you plan to resume.
Call `leg::open` with the operator part and `leg::With`. Keep the link,
the leg task and the optional limits. Give the link to the session
client. After the link closes, await `Leg::ended` for the result.
Dropping the handle leaves the task running. Use `abort` if you must
close the socket at once.

For `Miss::Unheard`, `over` gives the optional `PairEnd`. Use
`Miss::is_over` for the pair and configuration check. This check
alone treats no HTTP status as final. `Several` also checks the
dialect and refusals of the road.

On a node, give `reverse::Settings::steps` a `Steps::new` callback
to receive `Step` values. The default sends none. Set `yields` to
stand back after another node takes the name. It defaults to false.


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

`reverse::several::node::Node::serve` does the node's side by itself. It
makes a pair at each relay, sends each operator's part to the caller's
`publish` with the index of its relay, and renews the pair. It makes a new
pair after `Exit::Forbidden` or `Exit::PairExpired`. Give each new part to
`Several::replace` over a private channel. A running session does not wait
for a new pair by default: set `Several::wait_for_replacement`
(`resume::RESUME_DEADLINE` at most).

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

No optional feature is on by default.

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
| `fuzzing` | the readers of the wire for `fuzz/`. Enables `pair`. |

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
| the net's relay members (`pool::members::Member`) | `members` |
| `PODSSH_RELAY_RANK`; the settings file's `RelayRank no` and `RelayRank auto` | `rank`; `rank_by_file`, `rank_auto_by_file` |
| `PODSSH_RELAY_RANK_PACE` | `rank_pace` |
| `PODSSH_H2`, `PODSSH_QUIC`, `PODSSH_CLEARTEXT` | `h2`, `quic`, `cleartext` |
| `PODSSH_CACHE_DIR` | `Context::cache` (`Cache::new(places, chosen)`) |
| `PODSSH_SESSION_BUDGET` (podnet: `PODNET_RELAY_SESSION_BUDGET`, `--relay-budget`) | `session_budget`, parsed by `Settings::session_budget_from(text)`: a size in bytes with an optional unit (`k`, `m`, `g`, `t`, powers of 1024: `64MiB`), 1 MiB at least; `Settings::session_budget_check(flag, text)` gives the one line of a refusal, which names the flag. `relay::byte_budget(ctx, None)`, `RelayBudget::meter_for` and the edge leg of `pod-cloudflare` read it; it lowers the budget and never raises it. A text that `byte_budget(ctx, env)` takes as `env` comes before the field |
| (none) | `reads`: which reads of `/relays.json` the crate makes by itself, `Reads::Always` (the default), `Reads::AfterMint` (the pool of the default list after a mint, as v0.93.0) or `Reads::Never`. The page of `settings::Reads` has the cost of each one and the other connections that no call names |
| `PODSSH_RELAY`, `PODSSH_RELAY_FAILOVER` | the caller's own: `select_relays(flag, env, pool)` and `failover::Mode::from_setting(value, &names.failover)` take their text |
| `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` | the caller's dialer in `Context::way`, and `Context::proxy_of` |
| `PODSSH_RELAY_ADDR` | the pins of the caller's resolver |

See the [parity list, adoption map, tests and sources](REFERENCE.md#parity).
