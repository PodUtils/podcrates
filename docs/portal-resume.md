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

* The target and the slot of `--max-connections` belong to the session. A resume
  takes no slot, so it works on a full server.
* A session that waits ahead has its handshake done. Its target is dialed at its
  first byte, as with `dial=lazy` alone.
* When a WebSocket breaks, the session waits for TIME. The status counts it in
  `away`, and the log has `portal.away` and `portal.back`.
* A resume needs the id and the secret, which the first handshake set. At most 64
  resumes wait with no proof of a session, 30 s each.
* The end of the client's bytes ends that direction alone. The target sends on.
* The Close `1001` with `the server stops` or `ahead_over` is final. A client does
  not come back after it.
* When the target cannot be reached at the first byte, the end of the session has
  the word of the refusal, as `busy`.

## The limits

* A client must come back to the same process. After `--replace`, the old server
  carries its sessions for `--drain`, and the new one does not know them.
* A session of a client that is gone for good has its slot for TIME.
* Each session keeps what the other side did not acknowledge: 4 MiB each way at
  most. `portal.memory` counts 10 MiB for each connection.
* A client sends its first bytes with the opening of the session, or one round trip
  later. One that waited ahead has its session open.
* A dead network is found after 30 s with no byte.
* An entry in front must pass the query and `X-Podportal-Session`. A client that does
  not see the header takes the bytes of the layer for those of the target.
