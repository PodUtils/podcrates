# pod-ways

Select a stream for a resumable session. Serve several doors on one
keeper. The caller supplies the roads, doors and event sink. See the
[connection manual](MANUAL.md) for the order and the health events.

## Client

Implement `Road` for each carrier. Supply its `Facts`. The cost orders
roads in a group. The optional data limit is in bytes. The caller can
use it to set a transfer limit. A link starts at the session greeting.

Create one `Ways` with the roads and an optional list of road names.
Use `Ways::link` to get a stream for `pod_session::client::start`.
Give `Ways::connect()` to `pod_session::resume::run`. The stream
replays the greeting for the handshake. Only the winner sends an open
or resume request. Dropping an attempt must release its carrier resources.

`Ways::test` returns the result for each road in selection order.
`Ways::health` returns its last measured state. Each attempt has six
seconds to reach the greeting. A timeout doubles that road's bound,
up to 24 seconds. A greeting resets it. The session owns the deadline
and the wait between rounds.

## Node

Give `Stand::start` the doors and one `Shared` value. Each door gets
the same keeper, target opener, session settings and byte budget.
Implement `Door::listen` in two steps. Register the door, then return
a future that serves the registered door until it ends. Cancellation
of either future must release its resources.

Registration has a 24-second limit. After a failure or the end of
service the worker waits two seconds before registration. Use
`Stand::ready` to wait for a provider and `Stand::providers` to read
the current count. Use `Stand::stop` to cancel and join the workers.

## Integration

This crate has no carrier features. The caller supplies all settings
in memory. There are no environment variables or Cargo configuration
lines to move.

| Consumer | Code to replace at adoption | Shared API |
| --- | --- | --- |
| podssh | The races in `ssh/roads.rs` and `ssh/road_resume.rs` | `Ways::link` and `Ways::connect` |
| podssh | Node door supervision in `node_derp_roads.rs`, `node_iroh.rs` and `node_serve_roads.rs` | `Stand` |
| podnet | Road choice in `relay_reverse/legs.rs` and `relay_reverse/resume.rs` | `Ways` |
| podnet | The separate keeper in `derp.rs` | `Shared::keeper` |

The paused-clock tests cover the client race, the provider count and one
session across three link losses. Run `cargo test -p pod-ways --all-features`.
