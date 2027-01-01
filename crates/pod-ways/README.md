# pod-ways

Select a stream for a resumable session. Serve several doors on one
keeper. The caller supplies the roads, doors and event sink. See the
[connection manual](MANUAL.md) for the order and the health events.

## Carry a client stream

Give each road a unique id. Give this function an application stream
that already has end-to-end protection. The seal flag enables roads.
It does not encrypt data. Run the function on Tokio with time enabled.

```no_run
use pod_session::{Ask, OsEntropy, Settings, client};
use pod_ways::{Road, Ways};
use std::sync::Arc;
use tokio::io::DuplexStream;

async fn connect(
    roads: Vec<Arc<dyn Road>>,
    events: Arc<dyn pod_core::Events>,
    protected: DuplexStream,
) -> Result<client::Outcome, Box<dyn std::error::Error>> {
    let ways = Ways::new(roads, &[], events).sealed();
    let link = ways.link().await?;
    let settings = ways.settings(Settings { spare_links: true, ..Settings::default() });
    let client = client::start(link, Ask::New, settings, &mut OsEntropy).await?;
    Ok(ways.carry(client, protected, |_| {}, &mut OsEntropy).await)
}
```

Report a `Miss` from selection or a `ClientError` from startup.
Check `Outcome::Layer(ended)` for `ended.end`. In particular,
`End::GaveUp` means that the session could not resume.

## Client

For a custom carrier, implement `Road`. Supply its `Facts`. The cost orders
roads in a group. A link starts at the session greeting. `Road::limits`
gives the bytes of one link and the bytes in flight, as the carrier says
them now. Each link of the session takes those of its own road. A road
whose link writes in a task of its own implements `Road::settle`, so that
a program can exit after the session.

Each `Miss` has a `Cause` beside its words, for the exit code of a program:
`Away`, `Config`, `ByteLimit`, `Proxy`, `Clock`, `Expired`, `Refused`, `Busy`, `Offline` or
`Stopped`. It changes no retry of a road. When no road greets, `Ways::link`
gives the highest cause in this list among eligible roads: `Stopped` when the
relay said that the owner stopped the pair, else `Offline` when one server answered and
had no node, `Busy` for a 429, `Refused` when one refused and none said that, `Away` when each
road was silent. An empty list gives `Miss::Over(Cause::Away, …)`.
If all roads need a seal, expect `Miss::Over(Cause::Config, …)` for a
nonempty list without a seal. If every eligible road has spent its bytes,
expect `Miss::Over(Cause::ByteLimit, …)`.

Return `Miss::Again` for each failure that can pass, each HTTP status except 429
included. Return `Miss::Over` only when the far party says in its own
protocol that the pair, key or ticket is over, or when the configuration
of the road cannot work. Such a road is asked again after 1 minute, then
less often, up to 15 minutes. When all eligible roads rest, a new race can try a road
30 s after its refusal. `Ways::renew` ends the wait of a road that has a new
pair.

Return `Miss::Busy` for a server that takes no more requests for now, as a relay
with a 429, with the wait of its `Retry-After` when it gives one. The road, or the
door, is not asked before it, a minute at most. `Miss::retry_after` gives that
wait to the program.

Create one `Ways` with the roads and an optional list of road names.
Call `Ways::sealed` when the session is sealed end to end above the layer.
Without it, no road with `Facts::sealed_only` is used, also not at a
resume or a move. Use `Ways::link` to get a stream for
`pod_session::client::start_early`, with the settings of `Ways::settings` and
the first bytes of the session: `Begun::first` of `pod-e2e` for a sealed one.
Without them the start takes a round trip more. Then
give the client to `Ways::carry`. It runs the session until it ends.
No refusal of a road ends the session. Do not give a race of your own to
`pod_session::resume::run`: its first try after a loss has 6 s for all
roads, and rescue roads can start as late as 5 s
after the ordinary roads. They start sooner if all ordinary roads fail.
Within a group the next road starts after 2 s or when its immediate
predecessor fails. After `Miss::Again`, a road can retry after 5 s
while another attempt waits. Dropping an attempt must
release its carrier resources.

`Ways::carry` also takes the session back to a better road:

* A road of a better rank takes the session when it greets no later than
  2 s after the current one. The rank is the rescue group, then the
  caller's order, then the cost.
* Between two roads of one rank, the faster one takes it. The crate dials
  both at the same time. It does so only while the session carries less
  than or equal to 64 KiB per second over the sample. A peer must
  save at least 20 ms and 20 percent.
* Each move needs two answers. The first probe comes after 30 to 90 s.
  Each move doubles the base wait up to 32 minutes. The random
  factor still applies. After 2 hours without a move the base resets.

A road that greets and then loses the session within a minute goes behind
its group for 5 minutes. After two such links it goes behind the rescue
roads.

`Ways::test` probes all roads at once, even those that need a seal
or rest after a refusal. It reports spent roads without a dial. It
returns results in selection order and updates health.
`Ways::health` returns its last measured state, and `Ways::current` the
current or last road. The initial attempt has six seconds to reach the
greeting. A timeout doubles that road's bound, up to 24 seconds. A
greeting resets it. `Facts::greeting_limit` can shorten each wait. The session owns the deadline and the wait between
rounds.

Call `Farewell::of(&client)` before the session runs. Save the result
if it is `Some`. On stop, drop the future of `Ways::carry`. If you have
a farewell, call `Ways::leave` with it and a short limit. It
ends the session at the node over the first road that answers, also when
the road of the session is dead. If `leave` returns false, allow
the node to keep its place until the deadline.

A session agrees on its features on its first link and keeps them on each
later one. A road that names fewer features changes nothing, as the same
keeper serves it. The window and the bytes at which a link moves are those
of the road of each link.

A road starts 2 s after the one before it. A program that starts a process
for each session can keep the names of the roads that lost the last race,
and give them to `Ways::doubt`: the road behind such a road starts with it.
The order stays, and a greeting ends the doubt.

## Node

Give `Stand::start` the doors and one `Shared` value. Each door gets
the same keeper, target opener, session settings and byte budget. The
keeper is a `Keeper<pod_session::pipe::Pipe>`. The opener gives one end of
a `pod_session::pipe::pair` as the target of a new session. The
opener gets an `Admit`. It must call it once it knows the client, or at
once when it checks no key. If the call returns false, return an
error before you open the target. A session counts against the budget from then.
The opener does not learn the door or the key that a door checked. So check
the key of the client in the opener for each session: the function of the
iroh door is for that door alone, and a relay and DERP check no client key.

Implement `Door::listen` in two steps. Register the door, then return
a future that serves the registered door until it ends. A service that
connects again by itself tells each loss and each return to its `Seen`.
Give each link to `Shared::serve` with the window of the door's road. All
doors name the same features, as a session keeps those of its first link.
Cancellation of either future must release its resources.

Registration has a 24-second limit. After a failure or the end of
service the worker waits 1 s, then 2 s, 4 s and on to 30 s, each scaled
by a random factor from 0.5 to 1.5. A service of a minute sets the wait
back. A door that panics is tried again too. Use `Stand::ready` to wait
for a provider, `Stand::providers` to read the current count and
`Stand::doors` to read the state of each door.

A door whose pair ended returns `Miss::Over`, from `listen` or from its
service. It then rests for about 1 minute, doubled up to 15 minutes, with
a random part. `Stand::doors` shows the reason and the next try.
`Stand::renew` ends the rest once there is a new pair. Use `Stand::stop` to cancel
and join the workers. `Stand` forgets the sessions past their deadline.

A door that returns `Miss::Over` with `Cause::Stopped` ends the node on each way:
the owner stopped its pair. No new session opens. Each session of the keeper ends,
and the other doors stand for 3 s more, so that a client that resumes hears why.
Then each door closes, and none comes back, also not with a new pair.
`Stand::doors` shows the cause at once, and `Stand::stopped` returns when each
door is closed: end the program then, or start a new `Stand`.

## Carriers

Three features give roads and doors. All are off by default,
and the crate without them takes no carrier.

| Feature | Road | Door | Over |
| --- | --- | --- | --- |
| `relay` | `relay::RelayRoad` | `relay::RelayDoor` | A pair of the reverse road at one relay (`pod-relay`) |
| `derp` | `derp::DerpRoad` | `derp::DerpDoor` | A DERP server and its list (`pod-derp`) |
| `iroh` | `iroh::IrohRoad` | `iroh::IrohDoor` | A QUIC stream between endpoints of `pod-iroh` |

### iroh

Use `iroh::facts(provider)` for the relay operator. The default cost of 15
puts iroh between the relay and DERP. QUIC seals the stream. Set the node
key in `pod_iroh::Options`. Give the door a function that checks the peer
key before any stream opens. `IrohDoor::new` also takes the
`pod_session::Door` that the nodes of the process share. The door asks the
function for each connection and stream, and again for each open
connection at `Door::changed`. A no closes the connection, not the
session: only an end-to-end channel above it ends the session. Read `IrohDoor::ticket()` for the ticket at
the current home relay. Give the client road a shared `pod_iroh::Dialer`.

The door binds in its own worker and waits for a connected home relay.
A registration timeout starts the retry clock of that door. If the relay
disconnects later, the endpoint retries while direct streams stay up.
Each admitted stream uses `Shared::serve` and the keeper of all doors.

### The relay and DERP

`relay::facts` and `derp::facts` give the facts. The relay costs less than
DERP, so a session prefers it. The provider is the host of the relay, or
Tailscale: give two relays of one owner one name. Both roads are
`Facts::sealed_only`, as a third party reads what they carry. For a
session with no seal over a relay of the user's own, set it to `false`.

Each relay is a road and a door of its own, with its own pair. Use a reusable connect token. Keep the same relay
when you replace its pair. Give the new pair to `RelayRoad::replace` and `RelayDoor::renew`, then call
`Ways::renew` and `Stand::renew` with the id of the road.

`RelayDoor` connects again by itself, and renews its pair at half of its
life. A renewal that fails gives the event `way.unrenewed` and stays in
`DoorHealth::renewal` until one goes well (`way.renewed`). The door serves
until the end of its pair.

`RelayDoor` gives `Cause::Stopped` when the relay says that the owner stopped the
pair: in the Close of the socket, in the `403` to a node that was away at the stop,
or at a renewal. Each other `403` can pass and has the cause `Refused`.

A relay takes one node for a pair. When another host with the same pair takes
the name, `RelayDoor` gives it up: it says so in its health and in `way.down`,
rests as for `Miss::Over`, and joins again only once the name is free. A new
pair ends that. Give each host a pair of its own.

The causes: a road of either kind is `Offline` when its server answers and no
node greets, or when a relay answers 503 and says that it has no node. A 401
or a 403 is `Refused` with the words or the mark of the relay, and `Proxy` for
the page of a proxy or a filter on the way. DERP gives no `Refused`, and `DerpRoad` tells a refusal of the
proxy as `Away`, as its dialer gives words alone. A timeout before `Road::link` returns a stream is `Away`. A timeout
while waiting for the greeting on that stream is `Offline`.

`DerpDoor` tries the home of its ticket at each new connection. After three
failed tries in a row it goes to the other servers of its list. A node on
an alternate tests its first home with a bounded connection and a fresh pong.
If the trial fails, the node stays on the alternate. The trial takes
no new links. It serves its existing links until the last one ends
or the connection stops. A new trial uses the same connection if it
is still open. A stop closes both connections.
After a return, the node keeps the alternate for 30 s. If the home
fails in this time, the node uses the alternate at once. After 30 s
the alternate stays until its last link ends.
`Roam::moved` hears of each change.

The client disables `Settings::spare_links` by default. Enable it to
try a spare while the current link still runs. With a pending question,
`beside::spare_after` uses three round trips, clamped to 1 to 3 s.
With no estimate it uses 3 s. For an idle link the default silence
threshold is 20 s. These waits do not include the new handshake.

The tests with the relay of `pod-relay-serve` and the stand-in DERP server
are `crates/pod-relay-serve/tests/ways_doors.rs` and `ways_roads.rs`.

## Integration

The caller supplies settings in memory or reads a policy with `file::Rules`.

| Consumer | Code to replace at adoption | Shared API |
| --- | --- | --- |
| podssh | The races in `ssh/roads.rs` and `ssh/road_resume.rs` | `Ways::link` and `Ways::carry` |
| podssh | Node door supervision in `node_derp_roads.rs`, `node_iroh.rs` and `node_serve_roads.rs` | `Stand` |
| podnet | Road choice in `relay_reverse/legs.rs` and `relay_reverse/resume.rs` | `Ways` |
| podnet | The separate keeper in `derp.rs` | `Shared::keeper` |
| podssh, podnet | `reverse::several::Several` for more relays than one | A `RelayRoad` and a `RelayDoor` for each relay |

The paused-clock tests cover the client race, the way back to a better
road, the provider count and one session across three link losses. Run
`cargo test -p pod-ways --all-features`.

## Use ways.json

Use one JSON object. `order`, `forbid` and `rescue_only` are lists
of road ids. `servers` maps a carrier kind to a list of server strings.
`public` defaults to true. `limits` maps a road id to an object with
optional unsigned `bytes` and positive `greeting_ms`. Zero bytes
exclude a road. A spent stream returns `ConnectionAborted`.
These byte limits apply to client links, not to the node budget.

Pass the path and the inventory of possible roads to `file::Rules::read`.
Use `Rules::default()` for an absent optional file. Pass command line
options as one object to `Rules::parse` with the same inventory. Apply
them with `file.with_flags(flags)`. Each source must pass on its own.
Do not repeat a name in a list. Do not put a forbidden road in the
order, rescue list or limits of the same source. A flag replaces a
whole list, a server list for one kind or an individual limit field.
A road in a flag for order, rescue or limits cancels its file ban.

Build each kind from `Rules::servers(kind)` and, only if `Rules::public()`,
its third-party list. Mark a road `Facts::public = false` only when all
its servers, including fallback servers, are private. Give the candidate
facts to `Rules::facts`. Build the roads and doors from the returned facts.
Pass `Rules::order()` to `Ways::new`. Use one Ways per session. Each entry
keeps the remaining `Facts::session_bytes` across races, moves and renewals.

When all eligible roads have byte limits, a road reserves room when a
session first sends OPEN on it. It keeps the size of its greeting plus
256 bytes for the final authenticated close, inside the road's cap. The
client stops with `GiveUp::ByteLimit` when these roads have no data
allowance left. The node and client exchange the counts delivered to
their applications. Each reports the missing bytes if the count is known.
If the close cannot reach the node within one second, the client reports
unconfirmed delivery. An unreachable node keeps its usual deadline.

The README of pod-session, "Session byte limits", gives the meaning of
each count.

Allow for the first GREETING, OPEN and ACCEPT in addition to the reserve.
With default settings these records use 123, 118 and 54 bytes. The reserve
uses 379 bytes. This gives 674 bytes to start and 688 bytes to send one
byte in one DATA record. Allow more for replies, control records and new
links. A change of features can change the sizes. If the first OPEN and
the reply cannot fit, the road stops before it sends OPEN.

## Measure the roads

Call `Ways::measure` on the Ways that owns the session's byte allowances.
To include excluded roads, build it with `Rules::ways`. Give that method the
whole inventory. Its callback takes the configured facts and returns a road
with those facts, or `None` for a disabled carrier. A file ban or a missing
seal gives `Forbidden`. A disabled public list or carrier gives `Off`.
Only allowed roads and rescue roads get a link.

Connection time runs from the dial through the complete session greeting.
A peer that offers `probe.v1` answers three PINGs before OPEN. Each PONG
must match its PING. With no transfer, the third PING has value zero.
The node then closes the link after its PONG.
A rate check uploads one block and waits for its ACK.
It then requests the same block and checks it. The rates include the time
for the request or acknowledgement. They describe the transfer of that
block. An older peer gives its usual greeting. The client closes the link
and reports the connection time with `echo_supported` false.

The default bounds are 10 s per road, 30 s in all, four active links and
1 MiB of stream reads and writes in all. The caller can lower each.
Set `rate_bytes` to the payload size in each direction, up to 65528 bytes.
Zero skips both transfers. Carrier framing is outside the stream count.
A missing result field means that the check has no measurement for it.
Dropping the future cancels all active checks.

Run `cargo run -p pod-ways --features serde --example measure` for a
local peer, one line per road and the same report as JSON.
