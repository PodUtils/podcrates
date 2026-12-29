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

## Start a node

One registered door makes the node ready. Each door has its own retry
clock. A failed door can register again while the other doors serve. The
wait between two tries grows from one second to 30 s and has a random
part. The events way.up and way.down report each door too, with the reason.
A door whose pair or key ended is tried again after about one minute, then
less often, up to fifteen minutes. It is not dropped. The event way.few
fewer than three distinct providers with a ready door and names them. The event way.enough reports that three stand
again. Two doors with one provider count as one provider.
