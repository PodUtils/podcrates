# The wire of the relay of PodUtils

Wire version: 9

This page gives the bytes of the relay's roads of PodUtils in one place, with
a version. It is for another implementation: podnet, a Worker, a relay of
another language. Each rule is one short sentence. The prose and the reasons
are in `PodUtils/podssh:docs/relay.md`, `PodUtils/podssh:docs/reverse.md`
and `PodUtils/podssh:docs/design.md` (section 5). The default relay's own contract is pinned at
`crates/pod-relay/tests/spec/relay-spec-2026-10-03-r2.txt`; where this
page and that copy differ, the copy is what the default relay does.

Test vectors are in `crates/pod-relay/tests/vectors/`, and the vectors of
the token in `crates/pod-relay-core/vectors/tokens.json`. Two readers check
them: the test `crates/pod-relay/tests/wire_vectors.rs`, through the codecs
of `pod-session`, `pod-relay`, `pod-ws` and `pod-relay-core`, and
`scripts/check-wire-vectors.py`, written from this page alone. Section 7
gives the form of the vectors, and section 8 the versions.

## 1. Conventions

- Numbers on the wire are big-endian.
- "u8", "u16", "u32" and "u64" are unsigned integers of 1, 2, 4 and 8 bytes.
- Text is UTF-8.
- Hex in the vectors is lower-case, two digits a byte.
- base64url is RFC 4648, section 5, with no padding.

## 2. The forward road

- The client opens a WebSocket (RFC 6455) to `/connect/<host>/<port>`.
- Use HTTP/1.1 Upgrade over TLS on port 443 or HTTP/2 extended CONNECT when available.
- A successful WebSocket handshake returns 101 on HTTP/1.1 and 200 on HTTP/2.
- The token goes in the header `X-Relay-Token`.
- A lease goes in the header `X-Relay-Lease`, in the place of the token (section 3, "Leases").
- `?token=` and `/t/<token>/...` exist for a client with no headers; podssh never uses them.
- A web page is such a client: it sends `?token=`.
- The relay role takes an upgrade of `/connect/` and of `/v1/layer/` with each `Origin`.
- The token is the credential there, and no road takes a cookie.
- An IPv6 address is written bare in the path: `/connect/2001:db8::1/22`.
- With an eager dial, the relay connects to the target before the upgrade. A failed target connection gives HTTP `502`.
- The HTTP and layer handlers in `pod-relay-serve` check for a blocked port before name resolution. They return `400` with the reason.
- After the handshake, binary frames carry the raw TCP stream, both ways.
- There is no prefix and no subprotocol, and no control message but those of `?end=frame` and `?taken=frame`.
- Frame boundaries mean nothing; the receiver joins the bytes.
- A client masks each frame it sends, with a fresh key (RFC 6455, section 5.3).
- A server masks no frame.
- A length takes the shortest of its three forms (7 bits, 16 bits, 64 bits).
- No reserved bit is set; no extension is negotiated.
- A zero-length binary frame is a keepalive; the receiver skips it.
- The relay's largest frame is 262144 bytes; podssh sends 32 KiB at most in one.
- A Close payload is a u16 code, then a reason of 123 bytes at most.
- After the client's Close, the relay shuts the writing side of the target, and the target's bytes still come.
- A web page reads nothing after its own Close, so it asks for `?end=frame` in the upgrade.
- The relay role's first frame is then the text `{"type":"hello","end":"frame"}`, before a lazy dial too.
- A relay that does not know the option sends no such frame; the client then sends no end frame.
- The client's text frame `{"type":"end"}` shuts the writing side of the target, after the bytes before it.
- The session goes on: the target's bytes come until its own end, which closes `1000 target closed`.
- Payload after the end frame closes `1003 data after the end frame`; a second end frame is skipped.
- A reader of each of the two frames ignores the members that it does not know.
- The header `X-Relay-Session-Bytes` of the `101` (of the `200` over HTTP/2) gives the byte cap of the session, both ways together, in decimal digits. It is optional.
- 9007199254740991 or more is no cap. A value that is no whole number over 0 is as no header.
- A client takes that number before the kept `/relays.json`. A relay that the user did not name can lower the budget of the client with it, and never raise it.
- `/relays.json` has `forward.end` with the value `frame` where the relay takes the option.
- A WebSocket cannot tell a sender to wait, so a client asks for `?taken=frame`, alone or with other options.
- A client that sends a lease does not ask, as the lease signs its whole path.
- A relay that knows the option says its window N, in bytes, in the header `X-Relay-Taken` of the `101` (of the `200` over HTTP/2).
- Its first frame is one hello for all options: `{"type":"hello","taken":"frame","window":N}`, with `"end":"frame"` where that was asked too.
- A relay can count and take no end frame, as the Worker of the default relay: its hello then has no `end`, also when both were asked, and the client sends no end frame.
- N is the payload that the client may have sent and the relay has not counted: 3 MiB at a relay with a queue of 4 MiB, 16 MiB at the relay role.
- The relay's text frame `{"type":"taken","bytes":T}` counts all payload bytes from the start whose write to the target ended.
- The count says what the relay's connection to the target took. It says nothing of the program of the target.
- The relay sends a count after each N/8 more, and one when its last count is old; never more than one for each 64 KiB.
- Thus less than 64 KiB can stay uncounted. A client keeps no window under 128 KiB, and sends as with no option.
- The client keeps (sent - T) at N or less. With the header, it does so from its first byte.
- With no header, it sends with no wait until the hello comes, and what it sent before the hello counts.
- With no header and no hello as the first frame, it does so for the whole session.
- While an upload waits, the client reads the socket on into a buffer of 4 MiB, as the counts come behind the target's bytes.
- When that buffer is full too, the client sends with no window.
- A blocking caller that writes with no reader has the window by the header alone: with no header, it reads the hello at its first read.
- The end of the client's side (its Close, or the end frame) waits for no window.
- A T that falls, that passes what was sent, or that is no whole number is a fault: the client closes `1002`.
- A client ignores the members and the types of a text that it does not know; a client that did not ask gets no text.
- `/relays.json` has `forward.taken` with the value `frame` where the relay takes the option.
- The texts, with the reading of each, are `crates/pod-relay-core/vectors/taken.json`, beside the vectors of section 7.
- A normal end is `1000`; the other forward codes are in `PodUtils/podssh:docs/relay.md`, "Errors and close codes".
- The relay role also serves `/v1/layer/<host>/<port>`: the same upgrade, and each link carries the layer of section 5.

## 3. Tokens: `/v1/mint`

- `POST /v1/mint` with the body `{}` answers `200` and `{token, expires, scope}`.
- `expires` is milliseconds since the epoch; `scope` is the scope of the host's relay.
- Each answer of `/v1/mint`, each refusal of the relay role and `/relays.json` has `Access-Control-Allow-Origin: *`, so that a web page can read it.
- A page sends the mint with no `Content-Type` of its own; a `POST` in that form needs no preflight.
- Other answers: `405` method, `400` body, `413` body too large, `429` with `Retry-After`, `503` no minting.
- A token is `ephm1.` EXPIRY `.` SCOPE `.` MAC. Each deployment and each middleware makes and takes this one form.
- EXPIRY is the decimal milliseconds since the epoch at which it ends, with no leading zero, at most 2^53 - 1.
- SCOPE is `forward` (the ssh relay) or `iroh`. No other scope is taken.
- MAC is the lowercase hex (64 digits) of HMAC-SHA256 under the UTF-8 bytes of the secret of the scope.
- The message of the MAC is `ephm-token-v1`, a newline, EXPIRY, a newline, SCOPE.
- A secret has 32 bytes or more.
- A token lives 72 hours (259200000 ms) at most; a mint of a longer life is refused.
- A relay takes a token while `now < EXPIRY <= now + 259500000` (72 hours and 5 minutes), its scope is the relay's, and its MAC is right.
- The 5 minutes (300000 ms) let a relay take a token of a minter whose clock is ahead of the relay's clock.
- A relay compares the MAC in constant time with each secret of the scope: the current one, then the one before it.
- A relay that reads `Authorization` takes the token of `Bearer TOKEN` (the scheme in each case), else the query parameter `token`.
- It trims spaces and tabs from each value; an empty value is no token.
- A relay refuses, in this order: the form (`form`), a scope out of the set (`scope`), the scope of another relay (`other-scope`), a MAC that is not 64 lowercase hex digits (`mac-form`), the expiry (`expired`, `too-far`), no secret (`no-secret`), the MAC (`mac`).
- A refusal never holds the token, its MAC or a secret.
- Each upgrade checks the token once; no frame is checked.
- `POST /v1/mint?once=1` at the relay role gives a token of one upgrade, `once1.` EXPIRY `.` NONCE `.` MAC, and `"once": true`.
- Its NONCE is 16 random bytes in base64url; its MAC is over `once1.` EXPIRY `.` NONCE; it lives 5 minutes.
- A client treats a token as opaque text of 8 to 4096 printable ASCII bytes.
- Never write a whole token in a log, a URL or a document.

### Leases

- A lease is a credential of one use: an issuer's Ed25519 key signs it for one relay host, one path and one window.
- A client sends it in the header `X-Relay-Lease`, in the place of `X-Relay-Token`, on the forward and the reverse roads.
- A request with a lease holds no `X-Relay-Token`.
- Its text is `lease1.` and the base64url of its bytes.
- Its bytes are, in order: the magic `pod-lease/1` and a newline (12 bytes), the issuer's key (32), `nbf` u64, `exp` u64, a nonce (16), the audience (a u8 length, then its bytes), the target (a u16 length, then its bytes), then the signature (64).
- `nbf` and `exp` are seconds since the epoch; `exp` is after `nbf`, by at most 300 s.
- The audience is the relay's host name in lowercase, with no port and no last dot, of 1 to 253 bytes.
- The target is the path of the upgrade, of 1 to 1024 visible ASCII bytes; it starts with `/` and holds no `?` and no `#`.
- The signature is Ed25519 (RFC 8032), by the issuer's key, of each byte before the signature.
- The relay checks a lease before the upgrade, in this order: the form, the audience, the target, the issuer, the signature, the window.
- The relay compares the audience with its own host name in lowercase, with no last dot.
- The relay refuses a lease whose `nbf` is more than 10 s after its clock, or whose `exp` and 10 s passed.
- The relay takes each lease once; its digest, SHA-256 of the signed bytes, names it until its `exp` and 10 s pass.
- A refused lease is `403`; the reason (`form`, `audience`, `target`, `issuer`, `signature`, `life`, `early`, `expired`, `spent` or `full`) may follow `forward: ` in the body.
- A client sends a lease to its audience alone.

## 4. The reverse road

### Pairs

- `POST /v1/pair` with `{}` answers `{name, node_token, connect_token, stop_token, expires}`.
- `expires` is milliseconds since the epoch, 72 hours ahead at most.
- The body may have `"location_hint": TEXT`, a wish for the place of the pair: `wnam`, `enam`, `sam`, `weur`, `eeur`, `apac`, `oc`, `afr` or `me`.
- A relay ignores a value of `location_hint` that it does not know, of any type, and each unknown field: neither is a `400`.
- The answer may have `location_hint`, the hint that the relay applied, and `edge_colo`, the edge that answered; a relay of one place gives neither.
- The hint is no promise, and no answer gives the real place. A pair keeps its place for its life: a renewal does not move it.
- A client that gets `400` for a body with `location_hint` asks again with `{}`: an older `podrelay` takes no other body.
- A client refuses a pair with under 10 minutes left.
- The relay role adds `"once": true` to a pair whose connect token takes one upgrade.
- `GET /v1/status/<name>` with the connect token answers `{"online": BOOL, "sessions": N}`; the relay role adds `"expires": MS`.
- `POST /v1/stop/<name>` with the stop token answers `{"stopped": BOOL, "sessions": N}`.
- A stop that the relay could not write to its file is `503`: the pair ended, a restart can bring it back, and the same request again writes it.
- `POST /v1/renew/<name>` with the node token or the stop token answers `{"name": NAME, "expires": MS}`.
- A renewal moves the end to 72 hours from then, never earlier than it was; the three tokens stay.
- A renewal with the connect token, or of a pair that ended, gets the `403` of a failed authentication.
- A relay that renews no pair answers `404` or `405`, or a `400` that lists its reverse paths; one that renews with the stop token alone answers `403` to the node token.
- A failed authentication is `403 reverse: forbidden`, whichever token failed.
- The node token of a pair that its owner stopped gets `403 reverse: pair stopped`, at the node's upgrade and at a renewal, until the end that the pair had. Each other token of it gets `403 reverse: forbidden`.
- A node that reads `reverse: pair stopped` ends on each of its ways, and does not try again. It takes no other body for a stop.

### Labels

- A `podrelay` serves labelled pairs where `/relays.json` has `labels` with `version` 1; the default relay has none.
- `POST /v1/owner` with `{}` answers `{owner_token, owner, expires}`; `expires` is milliseconds since the epoch.
- `"life_s": N` asks for a life of N seconds, 60 to 2592000 (30 days); the default is 604800 (7 days).
- With an owner token in `X-Relay-Token`, the new token is of the same owner. With none, the owner is new.
- Where the relay mints for keys, the request has the proof of a key, as `/v1/pair`; the key names the owner, the same one each time.
- `"end_others": true` ends each token of the owner that was issued before; the answer has the next one and `"ended_others": true`.
- That needs an owner token, or the proof of a key where the relay mints for keys.
- An owner token is `own1.` OWNER `.` ISSUED `.` EXPIRY `.` MAC. A client treats it as opaque text.
- OWNER is 32 lowercase hex digits; ISSUED and EXPIRY are decimal milliseconds since the epoch, with no leading zero.
- MAC is the lowercase hex of HMAC-SHA256 under a secret of the scope `forward`, over `pod-owner-v1`, a newline, OWNER, a newline, ISSUED, a newline, EXPIRY.
- `POST /v1/pair` takes `"label": TEXT` with an owner token in `X-Relay-Token`; the answer repeats it.
- A label is 1 to 64 bytes of `a-z`, `0-9`, `.`, `-` and `_`, not first `.` or `-`. Two owners can use one label.
- `POST /v1/pair` takes `"ttl_s": N`, 60 to 259200, with a label or with none; the answer has `"fixed": true`.
- A renewal of a pair with a fixed end answers `200` with that end, and does not move it.
- A label or a `ttl_s` of another form is `400`, and a label with no good owner token `403`: the relay makes no pair.
- An older relay ignores both. A client that asked for one and does not read it in the answer stops the pair.
- `GET /v1/labels` answers `{owner, expires, labels: [{label, pairs, online, sessions}]}`.
- `GET /v1/labels/<label>` answers `{label, pairs: [{name, online, sessions, expires, fixed, halted}]}`; a label with no pair has an empty list.
- `POST /v1/labels/<label>/revoke` ends each pair of the label and answers `{label, revoked, nodes, sessions}`.
- Each of these pairs ends as `/v1/stop/` ends one: each socket gets `1001 operator stopped reverse relay`, and a node that was away reads `reverse: pair stopped`. A repeat answers `"revoked": 0`.
- A revoke that the relay could not write to its file is `503`: the pairs ended, and the client asks again.
- These requests take an owner token in `X-Relay-Token` alone, never in the URL.
- Each other token is `403 reverse: forbidden`. A token with a right MAC can get `403 reverse: owner token expired` or `403 reverse: owner token ended by its owner`.
- A pair past the bound of its label or of its owner is `429` with `Retry-After`.

### Sockets

- The node opens `/v1/node/<name>` with `node_token` in `X-Relay-Token`.
- The operator opens `/v1/connect/<name>` with `connect_token`.
- Each upgrade may state the road's dialect in `X-Podssh-Proto`; none means dialect 1.
- A relay that does not read the stated dialect answers `426`, its own dialect in `X-Podssh-Proto`.
- One node socket holds a name; a second gets `409`, with the age of the first in whole seconds in `X-Relay-Node-Age`.
- `/v1/node/<name>?replace=1` closes the older socket `1001 node replaced` and takes the new one at once.
- The operators of the older node get `1011 node disconnected`, never the `1001`.
- A second replacement of a name in 5 s gets `429` with `Retry-After`; the node that is there stays.
- A relay that does not know `?replace=1` answers `409`.
- A node asks for a replacement only when the older socket was its own; a node that was replaced does not ask.
- A request with no upgrade gets `426`.

### Frames of the node

- A binary frame of the node is the session id, then the payload, in ONE frame.
- The session id is 32 ASCII characters of `0-9a-f`.
- The payload is 0 to 65536 bytes; the frame is 32 to 65568 bytes.
- A frame under 32 bytes or over 65568 is closed `1009 bad multiplex frame`.
- An id with a byte outside `0-9a-f` (an upper-case letter too) is closed `1003 bad multiplex id`.
- A stream is cut into payloads of 65536 bytes at most; each frame carries the whole id.
- An empty payload leaves the id alone.
- Treat the id as opaque. The relay role drops late frames for a closed session of this node socket.
- An id that the role never issued on this socket closes it with `1003 unknown session id`.

### Frames of the operator

- A binary frame of the operator is the payload alone, 65536 bytes at most.
- A longer one is closed `1009 frame byte cap`.
- The relay reads no id in it: 32 hex characters at its start are payload.
- The operator never sends a text frame; one is closed `1003 binary frames required`.

### Control messages

- Control is a text frame of JSON, 4096 bytes at most, on the node's socket.
- Its member `type` names it; a reader keeps the members it does not know.
- The relay sends the node `hello`, `open {id}` and `close {id}`; the relay role also sends `spent {digest}`.
- `hello` may carry `version` (the dialect), `maxFrameBytes` and `maxSessions`; each is optional.
- `hello` to the node and `ready` to the operator may carry two limits of the relay, `queueBytes` and `sessionBytes`; each is optional ("Limits in the frames").
- A node with no `hello` takes 16 sessions and 65536 bytes.
- A `type` that a node does not know is read as unknown, never as a fault.
- The node sends `ready {id}`, `reject {id, reason}` or `close {id}`, with an optional `reason` in `close`.
- The node writes members in this order: `type`, `id`, then `reason`.
- The JSON has no space; a `"` in a reason is `\"`; other text is UTF-8 as it is.
- A `reject` or `close` whose frame would pass 4096 bytes has its reason halved, at a character boundary, until it fits.
- The node sends `ready` only once its local side has accepted.
- The operator receives `ready`, `reject` and `close` as text frames.
- A node can send `reject` after `ready` to interrupt a session. Treat `reverse::Outcome::Interrupted` as a failure. The stream can be incomplete.

### Limits in the frames

- `queueBytes` is the bytes that can wait at the relay for one receiver: `limits.reverse_queue_bytes` of `/relays.json`.
- `sessionBytes` is the byte cap of one session, both ways together: `limits.max_reverse_session_bytes`. 9007199254740991 or more is no cap.
- The relay writes the values that are in force for this pair when it sends the frame.
- The relay adds them to the `ready` of the node; the node never writes them.
- A value that is no whole number over 0 (0, a negative, a fraction, text, `true`) is as if it were not there. The frame stays good.
- For each of the two numbers, an end goes by the first that it has: what the relay said on this connection; the setting of its caller; the kept `/relays.json`; the default.
- A setting of the caller is a limit: the smaller one of it and of what the relay said counts.
- The defaults are a queue of 1 MiB and a cap of 64 MiB.
- An end keeps three quarters of the queue in flight, 6291456 bytes at most whatever the relay says, and an eighth of the cap at most.
- A queue under 1 MiB counts at once. A `sessionBytes` with no `queueBytes` never raises the window.
- An end makes no request for a number that the frame does not have.
- A reader of before ignores both members, as each member that it does not know.
- A relay in front that ends the WebSocket and holds less, or ends a session earlier, writes its own smaller number in both frames, in the header of section 2 and in `/relays.json`; it writes no larger one.
- One that ends the WebSocket and does not know the limits of the relay behind it removes the members. One that passes the bytes on changes nothing.

### Close codes

- A Close payload is a u16 code, then the reason in UTF-8.
- The relay cuts its own reason to 100 characters and 123 bytes.
- A client matches a row by the code and the reason, trimmed and in lower case.
- Else, for code 1000 or 1011, a reason that is `node-supplied`, `node supplied`, or exactly one of the node's refusals, is the row "node-supplied" of that code.
- The node's refusals, matched as written (case counts): `connection refused`, `refused`, `rejected`, `closed`, `target closed`, `no route to host`, `not listening`, `eof`, `session closed`.
- Else, codes 1008, 1009 and 1013 alone take their first row of the table.
- Else no row matches: the client does not retry.
- "Retry" says what may come again; "Resumes" says whether the layer carries its session on.

| Code | Reason | Retry | Resumes |
| --- | --- | --- | --- |
| 1001 | operator stopped reverse relay | never | no |
| 1001 | pair expired | new-pair | no |
| 1003 | unknown session id | new-session | yes |
| 1003 | invalid control json | never | no |
| 1003 | invalid session id | never | no |
| 1003 | unknown control type | never | no |
| 1003 | bad multiplex id | never | no |
| 1003 | data before ready | never | no |
| 1003 | binary frames required | never | no |
| 1008 | unknown role | reconnect | yes |
| 1008 | wait for ready | new-session | no |
| 1009 | control frame byte cap | never | no |
| 1009 | bad multiplex frame | never | no |
| 1009 | session byte cap | new-session | yes |
| 1009 | frame byte cap | never | no |
| 1011 | relay backpressure | never | yes |
| 1011 | node unavailable | reconnect | yes |
| 1011 | node offline | reconnect | yes |
| 1011 | node disconnected | reconnect | yes |
| 1011 | socket error | reconnect | yes |
| 1013 | node open timeout | new-session | yes |
| 1013 | reverse message rate cap | reconnect | yes |
| 1000 | node-supplied | never | yes |
| 1011 | node-supplied | never | yes |
| 1000 | session ended | never | yes |
| 1001 | node replaced | reconnect | yes |
| 1008 | not a member of the net | never | no |

- A close that matches no row resumes, but for codes 1001 to 1003, 1007 to 1010, and 4000 and up.
- A `podrelay` sends `1011 node session cap` for a node with no free session. A client reads it as `1011 node unavailable`.

## 5. The resumable layer

### Records

- A record is a u8 type, a u32 length, then a body of that length.
- The length is 65536 at most; a larger one is refused.
- A type outside `0x01` to `0x0c` is refused at its first byte.
- A body with bytes after its last field, or cut short, is refused.
- A decoder waits for more bytes while a header or a body is incomplete.
- A decode error breaks the link. Do not assume that the driver retries a protocol error.
- No type byte is printable, so an SSH server's first line is no record.

| Type | Record | Body |
| --- | --- | --- |
| 0x01 | GREETING | magic, version u8, role u8, nonce, features |
| 0x02 | OPEN | magic, version u8, role u8, nonce, then 0x00 and a public key (new) or 0x01 and a session id (resume), then features |
| 0x03 | ACCEPT | 0x00, a session id and a public key (new); or 0x01, an offset u64 and a proof (resume) |
| 0x04 | PROOF | an offset u64 and a proof |
| 0x05 | REFUSE | a code u8, then a reason |
| 0x06 | DATA | an offset u64, then at most 65528 data bytes |
| 0x07 | ACK | an offset u64 |
| 0x08 | PING | a value u64 |
| 0x09 | PONG | a value u64, then an offset u64 |
| 0x0a | CLOSE | a reason |
| 0x0b | RETIRE | nothing |
| 0x0c | END | an offset u64 |

- The magic is the 14 ASCII bytes `podssh-session`; any other is refused.
- The version is 1; each side names the highest it speaks.
- The roles are 1 a client, 2 a node, 3 a relay role or `podssh serve`.
- A nonce, a public key and a proof are 32 bytes; a session id is 16.
- Features are a count u8 (16 at most), then each name as a length u8 and the name.
- A feature name is 1 to 32 bytes of `a-z`, `0-9`, `.`, `-` and `_`; another is refused.
- A side ignores a feature name that it does not know.
- Names of this version: `replay.v1`, `heartbeat.v1`, `move.v1`, `keep.v1`, `once.v1`, `end.v1`, `better.v1`, `probe.v1`, `deadline.SECONDS`.
- A reason is the rest of the body, UTF-8, 1024 bytes at most.
- The REFUSE codes: 0 other, 1 unknown session, 2 wrong proof, 3 offset no longer kept, 4 version, 5 role, 6 busy, 7 protocol.
- A code or a role of a later version still decodes.

### The handshake

- The far end sends GREETING first. The client reads and checks GREETING before it sends OPEN.
- A new session: OPEN carries the client's X25519 public key; ACCEPT gives the id and the far end's key.
- The client can send DATA from offset 0 behind the OPEN of a new session, before ACCEPT. The far end reads it after ACCEPT, and drops it when it refuses.
- The secret is HKDF-SHA256 (RFC 5869) of 32 bytes.
- Its salt is the far end's nonce, then the client's nonce.
- Its input is the X25519 shared value.
- Its info is `podssh-session v1 secret`, a 0x00 byte, the id, the client's public key, then the far end's.
- A public key of low order is refused at both ends.
- A resume: OPEN names the session id; the client then sends PROOF.
- A proof is HMAC-SHA256 under the secret.
- Its message is a label, a 0x00 byte, the id, the far end's nonce, the client's nonce, then the prover's received offset as u64.
- The client's label is `podssh-session v1 client proof`; the far end's is `podssh-session v1 far proof`.
- The nonces are those of the link that carries the proof.
- The far end answers a good PROOF with ACCEPT (resume): its received offset and its own proof.
- For a voluntary move, the candidate far end offers `better.v1` in GREETING. The client requests it in its resume OPEN.
- With this feature, the far end keeps the old link after it sends ACCEPT. The client checks the proof and replay offset, then sends PING with value 0 to confirm. The far end consumes this record before it gives the link to the keeper. A failed handshake leaves the old link in place. After the confirmation the client sends RETIRE on the old link.
- The old link carries the session until the confirmation. So each side can acknowledge more there than the offset of its proof. After a voluntary move, a side sends again from the larger of the two: the proved offset, and the last offset that the peer acknowledged.
- For a resume that carries data, each side then sends again from the other's offset.

### The link check

- A client can check a link to a far end that names `probe.v1` in GREETING. It opens no session.
- The client sends PING with value 1 as its first record, in the place of OPEN.
- The far end answers each PING with PONG: the same value and offset 0.
- The client then sends PING with value 2, then PING with value 3.
- A third PING with value 0 ends the check after its PONG, with no transfer.
- For a rate check, the client sends one DATA at offset 0, and the far end answers ACK with its length.
- The client then sends PING with value 4. The far end sends the same DATA back and ends the link.

### Close at the session byte limit

The client reserves offset `18446744073709551614` (`u64::MAX - 1`,
hex `fffffffffffffffe`) in a resume PROOF for this close. The proof
covers this value in place of the client's received offset. The layer
version stays at 1. See the byte limit proof in `layer.json`.

1. When all eligible roads reach their limits, the client uses a fresh link.
   The keeper sends GREETING. The client sends a resume OPEN with no
   features, then PROOF with the reserved offset.
2. The keeper verifies the proof and sends the usual resume ACCEPT.
   Its offset counts received bytes. The keeper takes the session from
   the old link, forgets it and releases the target. Neither side replays data.
3. The client checks ACCEPT and sends ACK first. Its offset counts bytes
   written to the client application. The keeper reads that ACK and sends
   its ACK with the count written to the target. The link ends without CLOSE.
4. Each side counts bytes read from its application once. Subtract the
   final peer ACK from this count to get the number of undelivered bytes.
   A missing ACK or a count above the number sent leaves delivery unknown.
   The client allows 1 s for the close. The keeper allows 1 s for the ACK
   exchange and tries to send its own count even if the client ACK is absent.

A keeper that does not know the offset cannot send again from it. It ends the
session and the target, and sends REFUSE with code 3: the client reports that the
delivery is not known. A client that does not know the offset sends no such PROOF. It
gives up at its resume deadline, and the keeper keeps the target until its own.
### After the handshake

- Each side numbers its bytes from offset 0, across each link.
- DATA below the next expected offset loses its overlap; DATA above it ends the link.
- ACK, PONG and END carry offsets as described in the table.
- The DATA body includes the offset. A reader must accept any data length from zero through `MAX_DATA`.
- With `replay.v1`, a side acknowledges once 64 KiB of the peer's records reached its application, or half its window where that is less, the 13 bytes of each DATA head counted; else 200 ms after the first byte not acknowledged.
- CLOSE ends the session; the peer answers with its own CLOSE.
- RETIRE ends this link alone.
- Send END only if both sides named `end.v1`. It ends one direction. The other direction stays open.

## 6. Grants

- A grant is an OpenSSH user certificate of an Ed25519 key, signed by an Ed25519 key (OpenSSH's PROTOCOL.certkeys).
- A "string" is a u32 length, then its bytes.
- The certificate is, in order: the string `ssh-ed25519-cert-v01@openssh.com`, the nonce string, the key string (32 bytes), the serial u64, the type u32, the key id string, the principals string, valid-after u64, valid-before u64, the critical options string, the extensions string, the reserved string, the issuer's key string, then the signature string.
- The type of a grant is 1, a user certificate.
- The principals string holds a string for each principal.
- The options string holds, for each option, its name string, then its data string, in the order of their names.
- A grant has the critical option `once@podssh`, with empty data.
- A grant has no extension, and the reserved string is empty.
- The issuer's key string holds the string `ssh-ed25519`, then the 32-byte key string.
- The signature string holds the string `ssh-ed25519`, then the 64-byte signature string.
- The signature is Ed25519 (RFC 8032) of each byte before the signature string.
- Nothing follows the signature.
- A grant's digest is SHA-256 of the signed bytes; it names the grant once used.
- A principal is `node:` and the node's fingerprint, with `/ROUTE` for a route.
- A fingerprint is `SHA256:` and the base64 (standard, no padding) of SHA-256 of the key's SSH encoding.
- A key's SSH encoding is the string `ssh-ed25519`, then the 32-byte key string.
- An Ed25519 key in the vectors is made from its 32-byte seed, as RFC 8032 makes the public key of a private key.
- The grant travels inside the end-to-end channel, never in a URL.

### Bearers

- A bearer is the other form of a grant: a token that a key of the user signs, bound to one end-to-end channel.
- A bearer is 221 bytes, in order: the magic `pod-bearer/1` and a newline (13 bytes), the signer's key (32), the holder's key (32), `iat` u64, `exp` u64, the nonce (32), the `jti` (32), then the signature (64).
- A certificate starts with a zero byte, so the first byte tells the two forms apart.
- `iat` and `exp` are seconds since the epoch; `exp` is after `iat`, by at most 30 s.
- The holder is the operator's key that the end-to-end channel proves.
- The binding is SHA-256 of `pod-e2e grant binding`, a zero byte, and the Noise handshake hash after the second message of the handshake.
- The `jti` is HMAC-SHA-256 of the nonce, with the binding as the key.
- The signature is Ed25519 (RFC 8032), by the signer's key, of each byte before the signature.
- A node refuses a bearer whose holder is not the channel's operator key, whose signer it does not take, whose signature fails, whose `jti` is not the one of its channel, or whose `jti` it took already.
- A node refuses a bearer whose `iat` is more than 10 s after its clock, or whose `exp` and 10 s passed.
- A node's refusal names the form that it refused: a bearer in the words of a bearer, a certificate in the words of a grant. The reason stays in the node's log.

## 7. The vectors

Each vector file is JSON: `wire` (this page's version), `part`, `about`, and `vectors`.
Each vector has a `name` and a `kind`. Integers in the vectors are under 2^53.

### `forward.json`

- `frame`: `writer` (`server` or `client`), `fin`, `opcode`, `payload`, `mask` (a client's), and `hex`, the frame.
- `frame-refused`: `writer` and `hex`; a reader of that writer's frames refuses it.
- `session-header`: `value`, the text of `X-Relay-Session-Bytes`, and `session_bytes`, the cap read; null for none.

### `tokens.json`

- The file is `crates/pod-relay-core/vectors/tokens.json`. A secret is text; its bytes are its UTF-8.
- `mac`: `secret`, `exp`, `scope`; the `mac`.
- `mint`: `secret`, `scope`, `now_ms`, `life_ms`; the token's `exp` and `mac`, or the `error`: `short-secret`, `life` or `time`.
- `verify`: `secrets` (the current one first), the relay's `scope`, `parts`, `now_ms`; `valid`, and the index `secret` of the secret that takes it or the kind `refusal`.
- `issue`: `secret`, `scope`, `now_ms`, `ttl_ms`; the token's `exp` and `mac`, or `refused`. A `ttl_ms` of more than 259200000 is cut to 259200000; a short secret, a scope out of the set, a `ttl_ms` of 0 or an expiry after 2^53 - 1 is refused.
- `request`: `authorization` (the value of the header, or null) and `query` (the query parameter `token`, or null); the `token` that a relay reads, or null.
- The token is the `parts` joined by `.`; the files hold its parts alone.

### `leases.json`

- `lease`: `issuer_seed`, `issuer`, `audience`, `target`, `nbf`, `exp`, `nonce`, and `text`, the lease.
- `lease-refused`: `text`, the `audience` and the `target` of the check, `now`, and the `reason` of the first check that fails, with the issuer of the seed `42` repeated 32 times as the one key that the relay takes.

### `reverse.json`

- `node-frame`: `id`, `payload`, and `hex`, the frame.
- `operator-frame`: `payload` and `hex`.
- `node-frame-refused`: `hex`, the `error` (`frame-too-short` or `id-not-lowercase-hex`) and the relay's `close` code.
- `too-long`: `leg`, `payload_len` (of zero bytes), the `error` and the `close` code.
- `chunks`: `id`, `bytes_len` (of zero bytes), and the length of each node frame, `frame_lens`.
- `control-out`: `message`, the members; `text`, the exact JSON the node sends.
- `control-in`: `text` as received, and `message`, the members read; `{"type": "unknown"}` for a type not known.
- `limits`: `text`, a `hello` or a `ready` as received; `queue_bytes` and `session_bytes`, the limits read, null for none; and `window`, the most bytes in flight of an end with no other number.
- `control-cut`: `id`, a reason of `reason_len` bytes of `x` in a `reject`, and the `cut_len` that is sent.

### `closes.json`

- `close`: `code`, `reason`, the Close `payload`, whether a row is `matched`, its `retry` and whether it `resumes`.

### `layer.json`

- `record`: `record` (its name), `fields`, and `hex`, the record.
- The fields are the table's: `version`, `role`, `nonce`, `features`, `opening` (`new` or `resume`), `public`, `id`, `acceptance` (`new` or `resume`), `offset`, `proof`, `code`, `reason`, `bytes`, `value`.
- `refused`: `hex` and the `error`: `unknown-type`, `too-long` or `malformed`.
- `partial`: `hex`, which gives no record and no error.
- `secret`: the `fields` of the exchange, the `secret`, and for each offset of `proofs` the `client` and `far` proofs.

### `grants.json`

- `grant`: the seeds of the issuer, the key and the node; `route`; the fields of section 6; the `digest`; and `hex`, the certificate.
- `critical` is a list of `[name, data in hex]`, in the order of their names.
- `grant-forged`: `hex`, a certificate whose `serial` changed; it reads, and its signature fails.
- `grant-refused`: `hex`, which does not read.
- `bearer`: the seeds of the signer and the holder, the keys `signer` and `holder`, the `handshake_hash`, the `binding`, `iat`, `exp`, `nonce`, `jti`, and `hex`, the bearer.
- `bearer-refused`: `hex`, a `binding`, and the `reason` of the first check that fails, at `iat`, with a signer that the node takes: `form`, `signature`, `life` or `binding`.

## 8. Versions

A change of a vector needs a new version of this page. Add a row; never edit one.
The digest is SHA-256, in hex, of the vector files in the order of their names: for each, its name, a newline, then its bytes with each carriage return removed.

| Version | Date | Digest of the vectors |
| --- | --- | --- |
| 1 | 2026-11-17 | 35d1886cabad3c2027526ac909b285cee92bdbb148d0f3655f7acb6488eb106d |
| 2 | 2026-11-25 | 746b4c220aefa8080f5eeb61475ae02eeef87c0e57dd7ea92ddf5d6c61edd3b2 |
| 3 | 2026-12-04 | 2e69b5f98ef4026479676685c4799f70e10c83db26f3cfcc719397e0d6c1dd97 |
| 4 | 2026-12-08 | e8fa969d99abcd4785691959836c39942967f7c7ea0d74d7defa5f79dc5cf20b |
| 5 | 2026-12-08 | 854a8a140e3f9231786639e663f803f205af69b8448065cf49b9a378e89331f0 |
| 6 | 2026-12-25 | ce60a509d2d022cf44337b7dcfe9eb91cc584e17225e2c3b2bab1945d7832f00 |
| 7 | 2026-12-26 | da67fcb13e49a6a60b45f1820338a14d378a65368ad1c5aaa0a04a86a04728a9 |
| 8 | 2026-12-26 | 0682f31c3c6bd0000cbc9f61bca140db358832089d13a3a090b3b9deecad2228 |
| 9 | 2026-12-30 | 0609950fc000cb89071196bbf02decc5f02ca6fc85b7fbffcab8fa825657255a |
