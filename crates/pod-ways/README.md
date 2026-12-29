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

## Integration

This crate has no carrier features. The caller supplies all settings
in memory. There are no environment variables or Cargo configuration
lines to move.

| Consumer | Code to replace at adoption | Shared API |
| --- | --- | --- |
| podssh | The races in `ssh/roads.rs` and `ssh/road_resume.rs` | `Ways::link` and `Ways::carry` |
| podssh | Node door supervision in `node_derp_roads.rs`, `node_iroh.rs` and `node_serve_roads.rs` | `Stand` |
| podnet | Road choice in `relay_reverse/legs.rs` and `relay_reverse/resume.rs` | `Ways` |
| podnet | The separate keeper in `derp.rs` | `Shared::keeper` |

The paused-clock tests cover the client race, the way back to a better
road, the provider count and one session across three link losses. Run
`cargo test -p pod-ways --all-features`.
