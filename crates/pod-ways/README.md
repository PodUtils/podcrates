# pod-ways

Select a stream for a resumable session. Serve several doors on one
keeper. The caller supplies the roads, doors and event sink. See the
[connection manual](MANUAL.md) for the order and the health events.

## Client

Implement `Road` for each carrier. Supply its `Facts`. The cost orders
roads in a group. A link starts at the session greeting. `Road::limits`
gives the bytes of one link and the bytes in flight, as the carrier says
them now. Each link of the session takes those of its own road. A road
whose link writes in a task of its own implements `Road::settle`, so that
a program can exit after the session.

Each `Miss` has a `Cause` beside its words, for the exit code of a program:
`Away`, `Config`, `Proxy`, `Clock`, `Expired`, `Stopped`, `Refused` or
`Offline`. It changes no retry. When no road greets, `Ways::link` gives the
last of these causes that a road had: `Offline` when one server answered and
had no node, `Refused` when one refused and none said that, `Away` when each
road was silent.

Return `Miss::Again` for each failure that can pass, each HTTP status
included. Return `Miss::Over` only when the far party says in its own
protocol that the pair, key or ticket is over, or when the configuration
of the road cannot work. Such a road is asked again after 1 minute, then
less often, up to 15 minutes. When each road refused, each one is asked
again after 30 s. `Ways::renew` ends the wait of a road that has a new
pair.

Create one `Ways` with the roads and an optional list of road names.
Call `Ways::sealed` when the session is sealed end to end above the layer.
Without it, no road with `Facts::sealed_only` is used, also not at a
resume or a move. Use `Ways::link` to get a stream for
`pod_session::client::start`, with the settings of `Ways::settings`. Then
give the client to `Ways::carry`. It runs the session until it ends.
No refusal of a road ends the session. Do not give a race of your own to
`pod_session::resume::run`: its first try after a loss has 6 s for all
roads, and the rescue roads start after 5 s. Dropping an attempt must
release its carrier resources.

`Ways::carry` also takes the session back to a better road:

* A road of a better rank takes the session when it greets no later than
  2 s after the current one. The rank is the rescue group, then the
  caller's order, then the cost.
* Between two roads of one rank, the faster one takes it. The crate dials
  both at the same time. It does so only while the session carries less
  than 64 KiB in a second.
* Each move needs two answers. The first probe comes after 30 to 90 s.
  Each move doubles that wait, up to 32 minutes.

A road that greets and then loses the session within a minute goes behind
its group for 5 minutes. After two such links it goes behind the rescue
roads.

`Ways::test` returns the result for each road in selection order.
`Ways::health` returns its last measured state, and `Ways::current` the
road that carries the session. Each attempt has six seconds to reach the
greeting. A timeout doubles that road's bound, up to 24 seconds. A
greeting resets it. The session owns the deadline and the wait between
rounds.

A program that stops takes a `Farewell` before the session runs, drops the
future of `Ways::carry`, and calls `Ways::leave` with a short limit. It
ends the session at the node over the first road that answers, also when
the road of the session is dead.

A session agrees on its features on its first link and keeps them on each
later one. A road that names fewer features changes nothing, as the same
keeper serves it. The window and the bytes at which a link moves are those
of the road of each link.

## Node

Give `Stand::start` the doors and one `Shared` value. Each door gets
the same keeper, target opener, session settings and byte budget. The
opener gets an `Admit`. It must call it once it knows the client, or at
once when it checks no key. A session counts against the budget from then.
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
key before any stream opens. Read `IrohDoor::ticket()` for the ticket at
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

Each relay is a road and a door of its own, with its own pair. Give a new
pair to `RelayRoad::replace` and `RelayDoor::renew`, then call
`Ways::renew` and `Stand::renew` with the id of the road.

`RelayDoor` connects again by itself, and renews its pair at half of its
life. A renewal that fails gives the event `way.unrenewed` and stays in
`DoorHealth::renewal` until one goes well (`way.renewed`). The door serves
until the end of its pair.

A relay takes one node for a pair. When another host with the same pair takes
the name, `RelayDoor` gives it up: it says so in its health and in `way.down`,
rests as for `Miss::Over`, and joins again only once the name is free. A new
pair ends that. Give each host a pair of its own.

The causes: a road of either kind is `Offline` when its server answers and no
node greets, or when a relay answers 503 and says that it has no node. A 401
or a 403 is `Refused` with the words or the mark of the relay, and `Proxy` for
the page of a proxy or a filter on the way. DERP gives no `Refused`, and `DerpRoad` tells a refusal of the
proxy as `Away`, as its dialer gives words alone. An attempt that the race
cuts after its 6 s is `Away` too.

`DerpDoor` tries the home of its ticket at each new connection. After three
failed tries in a row it goes to the other servers of its list, and its
`Roam::moved` hears of each change.

Set `Settings::spare_links` at the client. Without it a road that goes
silent, with no reset, costs the 30 s of the heartbeat; with it, 3 s to 6 s.

The tests with the relay of `pod-relay-serve` and the stand-in DERP server
are `crates/pod-relay-serve/tests/ways_doors.rs` and `ways_roads.rs`.

## Integration

The caller supplies all settings in memory. There are no environment
variables or Cargo configuration lines to move.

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

Pass the path and the inventory of possible roads to `file::Rules::read`.
Use `Rules::default()` for an absent optional file. Pass command line
options as one object to `Rules::parse` with the same inventory. Apply
them with `file.with_flags(flags)`.

Build each kind from `Rules::servers(kind)` and, only if `Rules::public()`,
its third-party list. Mark a road `Facts::public = false` only when all
its servers, including fallback servers, are private. Give the candidate
facts to `Rules::facts`. Build the roads and doors from the returned facts.
Pass `Rules::order()` to `Ways::new`. Use one Ways per session. Each entry
keeps the remaining `Facts::session_bytes` across races, moves and renewals.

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
