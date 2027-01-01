# Connection roads

A road connects the client to the node. A door accepts links at the node.
Give each road a distinct name. Use the same provider name for doors that
depend on the same provider.

## Choose a road

The client tries the roads in the given order. It tries the other roads
in order of increasing cost. Equal costs keep their input order.
Each road gets a two-second head start. If it fails during that time,
the next road starts at once. The first session greeting selects the road.

Rescue roads form a second group. This group starts as soon as all
ordinary roads fail, or five seconds after the first attempt starts,
whichever comes first. A slow ordinary road can still win. The client
uses the same rule when a connection resumes.

A road that failed is tried again after five seconds, while another one of
the same race still waits for its answer.

A road can answer and then carry nothing. After such a link that lasted
less than a minute, the road goes behind its group for five minutes. After
two such links it goes behind the rescue roads.

## Return to a better road

While a session runs, the client tries the better roads again, one to two
minutes apart. A road that comes earlier in the order takes the session
back after two answers. It must answer no later than two seconds after the
current road. Between two roads of the same place and cost, the faster one
takes a quiet session. Each such move doubles the wait for the next one.

## Read road health

An untested road has unknown health. A greeting marks the road up.
A failed attempt or a read or write failure on the selected link marks
the road down. No failure removes a road. A road that refuses the pair or
the key is asked again after one minute, then less often, up to fifteen
minutes. When each road refuses, the client asks each one after 30 s.

The round trip is the elapsed time from the start of the attempt to the
first greeting byte. It includes the time to open the link. The state
has a start time. The last good time records the most recent greeting.
The road test reaches the greeting on each road, then closes
the link. It does not open an application.

The events way.up and way.down report changes of state. The event
way.took identifies the selected road. Times in event text are relative
to the start of the client.

## Relays and DERP

A relay is a road of its own, and so is DERP. The client takes the relay
first and DERP two seconds later. A session that ran over DERP goes back to
the relay some minutes after the relay returns.

A node stands at each relay with a pair of that relay. It renews the pair in
time. The event way.unrenewed says that a renewal failed, with the reason and
the end of the pair. Give the node a new pair before that end. The event
way.renewed says that a later renewal went well.

One pair is for one host. When a second host starts with the same pair, it
takes the name, and the door of the first one goes down with that reason. It
does not take the name back. Give each host a pair of its own.

## Start a node

One registered door makes the node ready. Each door has its own retry
clock. A failed door can register again while the other doors serve. The
wait between two tries grows from one second to 30 s and has a random
part. The events way.up and way.down report each door too, with the reason.
A door whose pair or key ended is tried again after about one minute, then
less often, up to fifteen minutes. It is not dropped. The event way.few reports
fewer than three distinct providers with a ready door and names them. The event way.enough reports that three stand
again. Two doors with one provider count as one provider.

## Set the roads in ways.json

Keep this file private. On Unix, give only the owner read and write access
(mode 0600). Use one JSON object. All keys are optional.

```json
{
  "order": ["iroh", "derp"],
  "forbid": ["mail"],
  "rescue_only": ["derp"],
  "servers": {"derp": ["my-server"]},
  "limits": {"derp": {"bytes": 1048576, "greeting_ms": 3000}},
  "public": false
}
```

Use road ids in the three lists and in limits. Use road kinds in servers.
Give the names of your own servers in order. The program adds servers of
other parties by default. Set public to false to use only your own.
Do not put a forbidden road in order, rescue_only or limits.
A rescue_only list replaces the default rescue group. Order applies
within each group. Other roads keep their costs.

The greeting_ms value caps each attempt in milliseconds. Use a positive
integer. The bytes value counts reads and writes on all selected links of
this road for one session. It includes the session handshake and replay.
It excludes probes that the client discards and carrier overhead.
Zero disables the road. Each other value is 1024 or more: less cannot carry
a session. At the limit, way.limit identifies the road.
The session resumes on another road. When each road has a limit and none has
bytes left, the session ends at both ends, and each one says how many bytes did
not arrive. A carrier can also have a separate limit on each link.

Command line options take precedence. A list replaces the corresponding
list. Server lists replace those of the same kind. A limit replaces the
same field for the same road. An explicit choice overrides a file ban.

## Use iroh

A node needs a key and a list of permitted client keys. The node gives
a ticket when it connects to a home relay. Use that ticket at the client.
The peers can use a direct path when UDP works. The relay carries the
traffic otherwise. If no relay answers, the other doors continue to serve.
The iroh door tries again until the node stops.
