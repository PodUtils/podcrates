# Nets at a public relay

A relay of the ssh contract can keep the member list of many nets that it
does not know before, and let the members of one list reach each other. The
machines of one owner then meet while the computer of the owner is off.
This page is the contract for the relay (in any language) and for its
clients. `podrelay` serves it with `--nets` (T-4529).

The words of this page:

* **Owner**: the holder of the key that signs the list of a net.
* **Index**: the part of the list that the relay reads: the owner, the
  serial, the times, the SHA-256 of the body and the keys of the members.
* **Body**: bytes that the relay does not read. podssh puts its signed
  document there.
* **Member**: a machine whose Ed25519 key is in the newest index.
* **Pair**, **node**, **leg**: as in the reverse road of the contract. A
  node keeps one socket for its pair. A leg is one session to that node.

The relay is not trusted with the content of a session: the two ends of a
leg run Noise with their own keys. The relay decides only who gets a leg.

## 1. The index

The index is ASCII text. Each line ends with one LF (`0x0a`), the last line
too. One space is between two words. This is an index with two members:

```
podssh-net-index 1
owner ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI...
serial 7
issued 1793577600
expires 1801353600
body 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08 812
member 1b2c...64 hex digits
member 7d8e...64 hex digits
```

| Line | Value |
| --- | --- |
| `podssh-net-index` | The version of the format: `1`. |
| `owner` | The type and the base64 (with its padding) of the public key, as in an OpenSSH `.pub` file, with no comment. |
| `serial` | 1 or more, and at most `issued`. Each change has a higher serial. |
| `issued` | When the owner signed it, in seconds since 1970. |
| `expires` | When it ends, in seconds since 1970: later than `issued`, and at most 34560000 s (400 days) later. |
| `body` | The SHA-256 of the body, in hexadecimal, and the count of its bytes (1 or more). |
| `member` | The raw 32 bytes of an Ed25519 public key, in hexadecimal. |

The rules of the bytes:

1. The lines come in this order. Each line but `member` occurs one time.
2. There are 0 to 512 `member` lines, in ascending order of their text,
   with no key two times.
3. Hexadecimal is in lower case.
4. A number is decimal, with no sign and no leading zero, and at most
   9007199254740991 (the largest exact integer of JavaScript).
5. `serial` is not higher than `issued`.
6. There is no CR, no tab, no comment, no empty line and no other space.

Rule 5 stops a lockout. Without it, a relay that lies says that it knows a
serial near the largest number, the owner signs the next one, and no change
after that has a higher one. With it, the highest serial that a relay takes
is 600 s ahead, so the owner can sign the next one after that time.

One index thus has one form. A simple reader takes the values, writes the
index again from them, and refuses the text when the two texts differ.

A **deletion** is an index with the line `deleted` in the place of the
lines `expires`, `body` and `member`:

```
podssh-net-index 1
owner ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI...
serial 8
issued 1793664000
deleted
```

A deletion ends 400 days after `issued`: the relay then refuses it, as it
refuses an index past `expires`.

The index can end before the document in its body. An owner whose document
lives longer than 400 days signs an index with a shorter end, and signs a
new one in time.

### The signature

The owner signs the bytes of the index with SSHSIG (`PROTOCOL.sshsig` of
OpenSSH), as `ssh-keygen -Y sign -n podssh-net-index` does:

* The namespace is `podssh-net-index`. The document in the body keeps its
  own namespace, `podssh-net`. A signature of one never passes for the
  other.
* The hash is `sha512`. The version is 1 and the reserved field is empty.
* The key in the signature is the key of the `owner` line.
* On the wire, the signature is the base64 of the SSHSIG blob in one line:
  the armour with no `-----` lines and no line ends. It has 248 characters
  for Ed25519, and the relay refuses one of more than 1024.

### The base64

Each base64 of this page (the owner's key, the signature of an index, the
body, the signature of a proof) has one form: the standard alphabet (`+` and
`/`), the padding with `=`, no space and no line end, and 0 in the bits that
are left over. A relay refuses each other form. `atob` of JavaScript takes
spaces, a text with no padding and loose bits, so check that `btoa(atob(x))`
is `x`. The code is that of the field: `bad_index`, `bad_signature`,
`bad_request` for the body, `bad_proof`.

The key signs these bytes: `SSHSIG`, then the strings `podssh-net-index`,
an empty string, `sha512` and the SHA-512 of the index, each string with
its length in 4 bytes, big-endian. For Ed25519 the blob then has 186 bytes.
The relay refuses a signature whose `S` is not less than the order of the
group, and a public key of small order. WebCrypto refuses the first; a
relay with WebCrypto can leave out the second check, as such a key harms
its own owner alone.

### The types of the owner's key

The relay verifies `ssh-ed25519`. An index of another type gets `422
key_type`, and `/relays.json` names the types that the relay takes, so that
a client can say so before it signs. The keys of the members are Ed25519
always.

### The size

The index and the body have at most 65536 bytes together. The document of
podssh has at most 61440 bytes, so its largest document leaves room for
about 50 members in the index.

## 2. The requests

`/v1/net/OWNER/...` has the four requests. OWNER is the SHA-256 of the SSH
encoding of the owner's public key (the bytes of its base64), in 64 lower
case hexadecimal digits: the digest of its OpenSSH fingerprint. The form is
the same for each type of key. The path does not show the key.

Each request is a `POST` with a JSON object. Each answer is a JSON object
with `Cache-Control: no-store`, but for a relay that does not serve this
page, whose `404` has any body.

| Path | Who | What |
| --- | --- | --- |
| `/v1/net/OWNER/put` | anyone who holds a list with the owner's signature | gives the relay a list or a deletion |
| `/v1/net/OWNER/get` | a member, the owner | reads the newest list |
| `/v1/net/OWNER/pair` | a member | makes the pair of its node |
| `/v1/net/OWNER/leg/KEY` | a member | gets a token of one leg to the node of KEY |

### put

```json
{"index": "podssh-net-index 1\nowner ...", "signature": "U1NIU0lH...", "body": "eyJw..."}
```

`body` is the base64 of the body. A deletion has no `body`. The request has
at most 98304 bytes.

The index and the body come in **one request**, and the relay keeps them in
one write. With two requests a relay could hold an index with the body of
another one: after a lost second request, or when two hosts of the owner
write at the same time. A member would then see a hash that does not fit,
and could not tell a fault from an attack. One request also needs no state
for a half write, which an abuser could fill.

A put needs no challenge. The signature of the owner is the right to write,
and the serial stops a replay. So a member can give its own copy to a relay
that lost its store, while the owner is away.

The relay checks in this order, and the first fault is the answer:

1. The size, then the index line by line: its form and the type of the
   owner's key. Then OWNER must be the digest of that key.
2. The signature.
3. The size and the SHA-256 of the body.
4. The owner, where the operator names the owners (`owner_refused`).
5. The serial against the one that the relay knows for OWNER (section 4).
6. The times: the end (`expires`, or 400 days after `issued` for a deletion)
   is later than now, `issued` is at most 600 s later than now, and `issued`
   is not earlier than that of the last serial.
7. The limits (section 6).

The answer, after the list is on the disk of the relay:

```json
{"serial": 7, "taken": 1793577612345, "now": 1793577612345, "changed": true}
```

The same index a second time is no fault: `"changed": false`, with the time
of the first one.

### The proof of a key

`get`, `pair` and `leg` ask for a key with the proof that the mint for keys
and `/v1/leg/KEY` use:

1. A request with no proof (`{}`) gets `401` with
   `{"challenge": C, "expires": MS, "sign": "podssh relay key, version 1"}`.
2. The client sends the request again with
   `{"key": HEX, "challenge": C, "signature": BASE64}`. The Ed25519 key
   signs `podssh relay key, version 1`, a zero byte, the `Host` of the
   request, a zero byte, the path with no query, a zero byte, and C.

The path is in the signature, so a proof for one request, one owner or one
node is no proof for another.

**The relay checks that the name is its own.** It has a list of its names.
The `Host` that the key signed must be one of them, with any port, in upper
or lower case. The name that TLS asked for, where there is one, must be one
of them too. Else the answer is `403 bad_proof`. It is not enough that the
two names agree. A hostile relay M can connect to this relay with its own
name in both, and give the challenge to a member that asked M. The member
signs the name of M, and M sends that proof here. A relay with no list of
its names must not serve nets. `podrelay` takes the names of `--name`. A
Worker takes them from its configuration, and never from the request; the
`Host` is the host of `request.url`.

The names of one relay belong to one operator, on each port. A member signs
the name that it dialed, and no name that the relay gives it.

The first request has a JSON object too. JSON that does not parse, a value
that is no object, a proof with a field that is absent or is no text, and a
`have` that is no whole number from 0 to 9007199254740991 get `400
bad_request`, and no challenge.

Each `200` of a proven request has the next challenge:

```json
"next": {"challenge": "c1....", "expires": 1793577912345}
```

A client signs it for its next request, and needs one round trip in the
place of two. A challenge lives 300 s. A challenge that ended, that was
used, or that the relay does not know (it started again) gets a new `401`,
not a refusal: the client signs the new one.

Replays: a challenge is good for one `pair` or one `leg`. For `get` it is
good until its end, and the relay keeps no state for it. Who can see a proof
of `get` can see its answer too, so a second use gives nothing new.

### get

The proof, and `"have": N`, the serial that the member holds (0 or no field:
none). The answer when the relay holds a serial that is not N:

```json
{"serial": 7, "taken": 1793577612345, "now": 1793578200000, "changed": true,
 "index": "...", "signature": "...", "body": "...", "next": {}}
```

When the relay holds serial N, `changed` is `false`, and `index`,
`signature` and `body` are not there. `serial`, `taken` and `now` are there
always, but for a serial that the relay does not know (below). `taken` is the time at which the relay took this serial, and `now`
is the clock of the relay, both in milliseconds. This answer has less than
400 bytes. It costs the relay one HMAC, one signature check and one look in
memory, and no write.

Only a key of the newest index and the owner read the list. Each other key
gets `403 not_listed`. A relay that holds no list of OWNER gives the same
answer, so a stranger who knows a public key does not learn whether its
owner uses this relay. A member that holds a list can learn more: it gives
its copy to `put`. `200` says that the relay had none, and `409` gives the
serial that is newer.

The owner reads also after a deletion, or after the relay dropped the list:
`{"serial": 8, "taken": MS, "now": MS, "changed": false, "held": false,
"deleted": true}`. So an owner that lost its files learns the serial that
its next index must pass.

When the relay does not know the serial (a damaged record, section 4), the
answer to the owner is `{"unknown": true, "now": MS, "changed": false, "held":
false}`, with no `serial`. The owner then takes the time in seconds as the
serial of its next index, or one more than its own last serial when that is
higher. The time is higher than each serial that it signed before, so its
members take the new list. With 1 they would keep the one that they hold.

No signature proves these answers: a client takes them
for the owner's own key alone. To a member, `"held": false` says only that
the relay has no list, and the member keeps its own.

A `serial` that no index proves is a bare number of the relay: the one with
`"held": false`, and the one in a refusal. A client refuses it when it is more
than 600 s ahead of its own clock, as no owner can have signed it. A serial
that a verified index has, or that the client sent as `have`, has no such
bound: the clock of a machine can be slow, and its list is good.

### pair

A member makes the pair of its node in the net of OWNER:

```json
{"name": "p-...", "node_token": "...", "stop_token": "...", "expires": MS, "next": {}}
```

The place of the pair, at a relay that has more places than one:

* The request can have `"location_hint": TEXT` beside the proof: one of the
  placement hints of Cloudflare, `wnam`, `enam`, `sam`, `weur`, `eeur`, `apac`,
  `oc`, `afr` or `me`. The proof does not sign it.
* The answer can have `"location_hint"`, the hint that the relay applied, and
  `"edge_colo"`, the edge that answered. Each of the three is optional.
* It is a wish and no promise, and nobody can read the real place.
* The relay ignores a value that it does not know, of any type. It is never a
  `400`, and it is not in the answer.
* With no hint that the relay knows, the pair takes the region of the node
  that asks: the node is the end that stays.
* A pair keeps its place for its life. A renewal does not move it.
* The hint gives no right: a key off the list gets `not_listed` with it too,
  and it changes no limit.

`podrelay` is one place: it ignores the hint, and its answer has neither field.

`/v1/node/NAME`, `/v1/renew/NAME` and `/v1/stop/NAME` take these tokens as for
each pair. So do `/v1/rotate/NAME`, `/v1/halt/NAME` and `/v1/resume/NAME` at a
relay that has them: no client of a net needs these three.
A pair of a net differs in this:

* It has no connect token. The only way to its node is a leg by key, so the
  relay knows the key behind each leg and can end the right ones.
* The `hello` to its node does not offer the tokens of one leg
  (`legTokens`), and a `token` frame of the node is an unknown control
  frame (`1003`): the relay could not know whom such a token is for.
* The node does not hear `spent`.

The net must be named. Another owner can write the key of any machine in an
index of its own, as a public key is public. Without this rule that owner
would get a leg to the machine, could use its 64 sessions, and could learn
when it is up. A machine in two nets makes two pairs.

A key has at most 4 pairs in one net, and a net has at most 128. At the
bound, the pair that has no node on its socket and ends first makes room.
When each has a node, the answer is `429 pairs_full`.

### leg

KEY is the key of the node, 64 lower case hexadecimal digits. Both keys must
be in the newest index of OWNER, and that index must not have ended. The
answer has the form of `/v1/leg/KEY`:

```json
{"name": "p-...", "token": "...", "expires": MS, "next": {}}
```

The token is good for one upgrade of `/v1/connect/NAME` within 300 s. The
relay looks at the list again at the upgrade, and refuses it there as each
other token (`403 reverse: forbidden`).

`/v1/leg/KEY` stays as it is for a relay that mints for one net or one list
of keys. It has no place for OWNER in the bytes that the key signs, so this
page has a path of its own.

## 3. The refusals

Each refusal but `401` has this body:

```json
{"code": "old_serial", "retry": false, "words": "...", "serial": 9}
```

`code` is for a program and does not change. `retry` says if the same
request can work later with no change by a person. With `true` there is a
`Retry-After` in seconds. `words` is for a person.

| Status | `code` | `retry` | When |
| --- | --- | --- | --- |
| 400 | `bad_request` | no | The path, the JSON or a field has a wrong form, or OWNER is not the digest of the key in the index. |
| 405 | `method` | no | Not a `POST`. |
| 401 | (the challenge) | sign it | No proof, or a challenge that ended, was used or is not known. |
| 403 | `bad_proof` | no | The key or the signature has a wrong form, the signature does not verify, or `Host` or the name of TLS is no name of this relay. |
| 403 | `not_listed` | no | No list of OWNER at this relay names the key. |
| 403 | `ended` | no | `pair`, `leg`: the index is past `expires`. The owner signs a new one. |
| 403 | `owner_refused` | no | `put`: the operator of the relay lets in named owners alone. |
| 404 | `not_in_net` | no | `leg`: KEY is not in the list. |
| 404 | `no_node` | yes | `leg`: the node of KEY is not on its socket in this net. |
| 409 | `old_serial` | no | `put`: the relay knows a higher serial, which `serial` gives; `deleted` says if it is a deletion. |
| 409 | `serial_conflict` | no | `put`: the relay knows another index with this serial. |
| 413 | `too_large` | no | The request, or the index with its body, is too large, on each version of HTTP. |
| 422 | `bad_index` | no | The index is not in the form of section 1. |
| 422 | `key_type` | no | The relay does not verify this type of key. |
| 422 | `bad_signature` | no | The signature is not the owner's for this index in this namespace. |
| 422 | `bad_body` | no | The body does not have the size and the SHA-256 of the index. |
| 422 | `ended` | no | `put`: `expires`, or 400 days after `issued` of a deletion, is not later than the clock of the relay (`now`). |
| 422 | `clock` | no | `put`: `issued` is more than 600 s after `now`, or before that of the last serial. |
| 429 | `slow_down` | yes | A rate of section 6. |
| 429 | `pairs_full` | yes | `pair`: the key or the net has its pairs, each with a node. |
| 503 | `store` | yes | The relay could not write, or cannot read the names of its owners now. Nothing changed. |
| 503 | `parting` | yes | `put`: the list is in force, and a session of a key that it removed can still be open. Put the same index again: `200` comes when each one ended. |
| 507 | `full` | no | `put` of a list by an owner with no place, or of anything by an owner that the relay does not know, at a full relay (section 6). Use another relay. |

A client that gets a status with no `code` treats 5xx and 429 as "try
again" and each other status as "will not work". `404` with no `code` says
that the relay does not serve nets.

## 4. The serial, a deletion and a restart

The relay keeps for each OWNER one record: the serial, `issued`, the
SHA-256 of the index, when it was taken, and the list while it is held. The
rules of a put against that record:

| The serial of the put | The record | Answer |
| --- | --- | --- |
| higher | any | taken |
| the same | the same index, and the list is held or it is a deletion | `200`, `changed: false` |
| the same | the same index, and the relay had dropped the list | taken again |
| the same | another index | `409 serial_conflict` |
| lower | any | `409 old_serial` |

A list goes in these ways, and each leaves the **floor**: the record with no
list. It has no member key and no body.

* The owner puts a deletion.
* No member and no owner asked for it, and none put it, for 30 days.
* Its index ended 30 days ago. Until then the members can read it, and can
  say why they have no leg.
* The operator names the owners, and does not name this one.

**How long the floor stays.** An index lives at most 400 days, and `issued`
never goes back from one serial to the next. So 400 days and 600 s after
`issued` of the floor, each older index of that owner has ended, and step 6
of `put` refuses it. The relay forgets the floor 2 h after that. Before that time it
never drops one, also not when its store is full. The limit of 400 days has
no other purpose.

**A wrong clock.** A relay that starts with a clock that is a year ahead
would forget floors that still protect. So the time drops no list and
forgets no floor until the relay ran 24 h, and its wall clock moved as its
monotonic clock did, at most 600 s apart. When the two disagree, the 24 h
begin again. The relay writes each hour how long they agreed, with the time.
After a restart the 24 h go on when the clock is 0 to 2 h past that time: a
relay that starts each day must forget too, or its places and its records
fill for ever. When the clock is before that time or further past it, the 24 h
begin again. So a start can pass with a clock that is 2 h ahead, and the floor
stays 2 h longer for that. A Worker has no monotonic clock and no long process: it can use
the clock of its platform, which the platform sets.

The relay writes the record to disk before it answers a put, whole and in
one step, and it reads the records at its start.

**A record that is damaged** stops no other net. The relay read the file, and
it is no record, or it is too large to be one. The relay sets it aside with a
warning, and does not know the serial of that owner. A file that the host does
not let the relay read (its mode, its user, a fault of the disk) is not
damaged: the relay does not start, and names the file and the repair. Else a
copy of the directory with other modes would lose each net.

For a damaged record the relay refuses each index whose `issued` is not more
than 600 s later than the time at which the file was written (`422 clock`):
the record held no index that was issued later, so no older list comes back.
The members have no list until the owner signs a new one. A damaged file of
pairs is set aside too, and the nodes of that net pair again.

A restart keeps the pairs too: the name, the end, the digests of the tokens,
the net and the key of each one. A node comes back with its node token, and
its peers draw new legs. The tokens of one leg and the challenges are in
memory alone.

## 5. Removed members and ended lists

When the relay takes an index, and before it answers the put:

1. From the moment that the new list holds, each request of a key that is
   not in it gets `not_listed`.
2. Each pair that such a key made in this net ends: its node and its legs
   get the close `1008 not a member of the net`, and its tokens are refused.
3. Each leg that such a key opened ends with the same close, and the node at
   its other end hears `close` for that session.
4. Each token of one leg that such a key drew is refused at its upgrade.

A relay whose sessions live in other processes can fail to reach one of them. It
gives no new leg to a removed key in any case, tries again by itself, and answers
`503 parting` until each such session ended: a `200` always means that no session
of a removed key is open.

A leg that begins while the put runs must not slip through. The relay looks
at the list again after the session is in its table, and ends it when the
key is gone. The node hears `open` only while the session is in the table,
and never a `close` before its `open`. A deletion and a dropped list do the
same with each pair of the net.

This ends what goes through this relay. A leg by another road (a direct
path, DERP) is not the relay's. Each node must also take the new list and
refuse the key itself.

When an index passes `expires`, `pair` and `leg` are refused and the list
can still be read. Open legs and the sockets of nodes stay, so that a new
index needs no new pairs.

### The clock

**The clock of the relay counts** for what the relay does. The relay must
decide with no other party present, and each other clock comes from a party
that can gain by a lie: a machine that was thrown out, or whose list ended,
says that it is earlier. A member uses its own clock for what it does itself.

When the clocks differ: `now` is in each answer, so an owner and a member
can see the difference. The owner sees `422 ended` or `422 clock` with `now`
at once, at the put. An `issued` up to 600 s ahead is allowed. A relay whose
clock runs ahead refuses legs too early; one whose clock is behind gives
legs too long, and the nodes, which check `expires` with their own clocks,
refuse those.

## 6. Limits and abuse

A key costs nothing, so an open relay will get lists of strangers. The
values are those of `podrelay`; `/relays.json` gives those in force. Another
relay can have other values, but must keep the two rules below the table.

| What an abuser does | Limit | At the limit |
| --- | --- | --- |
| Large lists | 65536 bytes, 512 members | 413, 422 |
| Many owners | 256 places | 507 `full` for an owner with no place |
| Many new owners from one address | 8 in 24 h (an IPv6 address counts by its /64) | 429 |
| Many new owners in all | 160 in 24 h | 429 |
| Lists that are made and left | 30 days with no use | dropped; the floor stays, and the place for 30 days more |
| Floors | 65536 records | 507 `full` for a new owner |
| Many writes of one owner | 120 changes in 1 h | 429 |
| Guesses of an owner or of a key | 600 requests in 60 s of one address | 429 |
| Pairs | 4 of a key in a net, 128 of a net | the oldest with no node, else 429 |
| Sockets | the caps of the relay for connections | as for each road |

**The owners that are there.** An owner has a place from its first put until
30 days after its list went by a deletion or by the time. A place counts at
the full size of a list, so no change of an owner with a place needs room,
and its list can come back to a full relay. A full store refuses an owner
with no place. It never drops, shortens or delays a list, a floor or a pair
of another owner for it. An owner that stays away longer keeps its floor,
and needs a free place as a new owner does: with a place for each floor, a
flood that makes and deletes lists could bring back 64000 of them at once,
which is 4 GiB.

A deletion by an owner that the relay knows needs no place, also at a full
relay: else the old list could come back to a relay that dropped it, with the
machine that the owner throws out. Such a deletion gives no place either.

The pairs of nets do not count in the table of the other pairs, and each net
has its own count, so no owner uses the places of another one.

**The floors.** The new owners in 24 h, times the 400 days of a floor, must
be at most the records: 160 x 400 = 64000. So a flood cannot fill the store
with floors for 400 days.

A flood can use the 160 places of a day and the 256 lists, and then keep
new owners out while it lasts. No rule can tell a new owner from an abuser
here. An operator who sees it in `/health` names the owners that the relay
takes (`--nets keys:FILE`), or gives the relay more lists. The relay then
drops the lists of the other owners at its start and each hour, and keeps
their floors. Where the operator names the owners, the lists that are held
count, and a floor has no place. Names that cannot be read, or a file with
no key, drop no list and take no new one (`503 store`).

A guess is hopeless: OWNER and KEY have 256 bits, and a key that is known
still needs its signature.

## 7. What the relay learns, and what a bad relay can do

The relay sees the key of the owner, the keys of the members and each
change of them, the size of the body, the addresses of the machines, and
who draws a leg to whom, when, and how many bytes it carries. It sees the
body: podssh's document has names, roles and tickets in clear. podssh can
encrypt the body with no change of this page. The relay does not see what a
session carries.

A relay cannot make a list or a member: both need the owner's signature.
A relay that lies can do this:

| The relay | Who sees it |
| --- | --- |
| says a serial that no owner signed | the client: a bare serial past its own clock is refused; a lower one costs the owner some serials |
| says that the owner deleted the list | nobody at once: a member keeps its own list, and asks the others |
| uses the proof of a member at another relay | the other relay, which takes its own names alone |
| gives an older list than a member holds | the member: `serial` is under its own. It keeps its list, and can put it. |
| holds back a new list from all | the owner, who reads back what it put; a member that meets another member with a higher serial in the Noise channel |
| shows the new list to the owner and the old one to a member | the member, at its first session with a member that has the new one |
| holds back each list after some time | each member, when its own index ends |
| gives legs to a machine that was thrown out | the node, which refuses the key in the Noise handshake |
| refuses legs, or loses the store | the members, who use another road or another relay |

Thus a member must check each list itself: the signature with the owner's
key that it knows, the SHA-256 of the body, and a serial that is not lower
than its own. `taken` and `now` are words of the relay, not of the owner:
they help a person to find a fault, and prove nothing. An index that ends
soon limits how long a relay can hold back a change.

## 8. The owner

* **The owner wants the list gone.** It puts a deletion. The members lose
  their pairs and legs at once. The floor stays as section 4 says: the
  digest of the key, a serial, two times and a hash.
* **The owner loses its key.** Nobody can change or delete the list. It ends
  at `expires`, and is dropped 30 days later. A new key is a new net, and
  each machine must be told of it on another way. The operator of the relay
  can remove the record.
* **The key of the owner is stolen.** The thief can sign each list. The
  highest serial wins, so the owner cannot win back the net. It must tell
  its machines to leave it. A short `expires` does not help against this.

## 9. How a relay shows it

`/relays.json` has the member `nets`, and no such member when nets are off:

```json
"nets": {
  "version": 1,
  "owners": "anyone",
  "owner_keys": ["ssh-ed25519"],
  "limits": {
    "list_bytes": 65536, "request_bytes": 98304, "members": 512, "life_s": 34560000, "ahead_s": 600,
    "lists": 256, "unused_s": 2592000, "ended_s": 2592000, "changes_per_hour": 120,
    "new_owners_per_address_day": 8, "new_owners_per_day": 160, "requests_per_minute": 600,
    "pairs_per_key": 4, "pairs_per_net": 128, "leg_token_s": 300, "challenge_s": 300
  }
}
```

`owners` is `anyone`, or `listed` where the operator names the owners.
`/health` has `"nets": {"lists": N, "floors": N, "pairs": N}` with no name
and no key.

A member asks `get` each minute or so, with a random part in the wait, so
that 30 machines that started together do not ask together. After `retry:
true` it waits for `Retry-After`. After `not_listed` it puts its own copy
one time, and then asks each 10 minutes or less often.

## 10. Test vectors

`crates/pod-relay-core/vectors/net-index.json` has the vectors. Each row of
`puts` has an OWNER, the clock of the relay, the record that the relay has
(`held`, or none), the three fields of a put, and what the relay says:
`taken`, `same`, or a `code` of section 3. There is one row for each kind of
good index and one for each fault of one put. `body_zeros` in the place of
`body` is a body of so many zero bytes. `proofs` has the bytes that a key
signs and the signature, with the names of the relay, the `Host` and the
name of TLS (`sni`) of the request, and what the relay says: `ok` or
`bad_proof`. `asks` has the body of a `get`, `pair` or `leg`, and what it is:
`bare`, `proof` or `bad_request`. `owner_ids` has the digest of a public key.

`scripts/net-index-vectors.py` writes the file and checks it, from this page
alone. It shares no code with the Rust reader.
