# A session that outlives its WebSocket

`podportal serve --resume TIME` (`crates/pod-portal`), and the client of it
(`crates/pod-dial`). The bytes go over the resumable layer of `crates/pod-session`:
its records have offsets, and a resume proves the secret of the session.

## The upgrade

| The query of the client | The answer of a server with `--resume` |
| --- | --- |
| `session=new`, with `dial=lazy` or without | `101` with `X-Podportal-Session: pod-session.v1`, and a new session |
| `session=resume` | the same `101`, for one more WebSocket of a session |
| none of them | a plain connection |

A server with no `--resume` gives no such header, and the connection is plain. The
token, the `Origin` and the name of the target are checked for each WebSocket.
After the `101`, each binary message has bytes of the layer. The server speaks
first (`GREETING`), and names in it how long it keeps a session.

## The session

* The target belongs to the session. A session whose client is away takes no place of
  `--max-connections`. It has a place again when its client comes back, also on a full
  server.
* As many sessions as `--max-connections` can be away. With one more, the session
  whose client is away the longest ends, and that client hears `away_full`. A session
  that waits ahead does not count: it has its place of `--max-ahead`.
* A session that waits ahead has its handshake done. Its target is dialed at its
  first byte, as with `dial=lazy` alone.
* When a WebSocket breaks, the session waits for TIME. The status counts it in
  `away`, and the log has `portal.away` and `portal.back`.
* A resume needs the id and the secret, which the first handshake set. At most 64
  resumes wait with no proof of a session, 30 s each.
* A line that is cut in the opening can leave a session that its client does not
  know. Until the client said something after the answer, as the ping of `pod-dial`, the
  session waits for two minutes at most.
* A resume that a slow line brings after the session went on takes nothing: it asks for
  bytes that its client has since.
* The id of a session that ended stays for TIME, with no target and no slot, where the
  client can have lost the last word. Its resume hears how the session ended.
* The end of the client's bytes ends that direction alone. The target sends on.
* The Close `1001` with `the server stops` or `ahead_over` is final. A client does
  not come back after it.
* When the target cannot be reached at the first byte, the end of the session has
  the word of the refusal, as `busy`.

## A line that stands still

A command that runs over the session does not end. Each end finds the dead line after
30 s with no byte, and the client tries to come back, with a pause of 5 s at most
between two tries. Give `--resume` more than the longest silence: the session ends when
it is over, and the command with it. `--resume 1h` covers a night with silences of 25
minutes.

* **Each end holds a bounded part.** For each direction, the side that sends keeps
  4 MiB that the other side did not acknowledge, and up to 2 MiB in its pipes. The side
  that receives holds at most the same window for a slow reader, also after many
  resumes: a resume asks again for the bytes that the reader did not take. The server
  holds 5 MiB of a client at most, and reads a client with a larger window no more.
* **A program that writes faster waits.** At 20 MB/s, the 4 MiB and the buffers of the
  kernel are full after less than a second. Then `podportal` reads the target no more,
  the SSH server takes no more output, and the `write` of the program waits. It gets no
  error and no signal. When the line comes back, the program goes on where it stood.
  Nothing is dropped and nothing goes to a disk. A program that must not stand still,
  such as one with a time limit of its own, writes to a file on its machine.
* **What can still end the command** is a keepalive above the session. An SSH client
  with `ServerAliveInterval 15` and the usual count of 3 ends after 45 s with no
  answer, and an SSH server with `ClientAliveInterval` does the same. Turn both off, or
  give them more time than `--resume`. A caller of `pod-dial` ends no stream whose
  `End::resumes()` is true for its silence: `End::away()` says that it waits, and until
  when, but only 30 s after the last byte.
* **A refusal does not end it.** When the sign-in ended meanwhile, or another network
  answers, the client tries on for the time of the session, and the event `dial.refused`
  says why. An unknown target, or a server with no `--resume`, is the end.

## The limits

* A client must come back to the same process. After `--replace`, the old server
  carries its sessions for `--drain`, and the new one does not know them.
  The client hears within a round trip that the server does not know the session, and
  `Error::sent()` says whether the target had its bytes: the command can have run.
* A caller that drops its stream ends the session, also after it ended its side: the
  slot is free some seconds later. A client that was killed, or that left while the line
  was away, leaves a session for TIME. It keeps no login out. The status counts it in `away`.
* `portal.memory` counts two connections for each one of the limit, as the clients that
  are away can come back to a full server, and 15 MiB more for each of them.
* A client sends its first bytes with the opening of the session, or one round trip
  later. One that waited ahead has its session open.
* An entry in front must pass the query and `X-Podportal-Session`. With no query, the
  connection is plain. With no header, the client ends the stream with an error that
  names the header, and gives no byte of the layer to its caller.
