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

## Read road health

An untested road has unknown health. A greeting marks the road up.
A failed attempt or a read or write failure on the selected link marks
the road down. A road can recover from a temporary failure. A permanent
refusal removes that road from further attempts with this client.

The round trip is the elapsed time from the start of the attempt to the
first greeting byte. It includes the time to open the link. The state
has a start time. The last good time records the most recent greeting.
The road test reaches the greeting on each eligible road, then closes
the link. It does not open an application.

The events way.up and way.down report changes of state. The event
way.took identifies the selected road. Times in event text are relative
to the start of the client.

## Start a node

One registered door makes the node ready. Each door has its own retry
clock. A failed door can register again while the other doors serve.
The event way.few reports fewer than three distinct providers with a
ready door. Two doors with one provider count as one provider.
