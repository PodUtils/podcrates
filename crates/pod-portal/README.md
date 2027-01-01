# pod-portal

A server of plain WebSockets (RFC 6455) that copies each one to a TCP
target that its start names, and the binary `podportal`. TLS ends in front
of it, at the entry of a platform or a reverse proxy. It needs no root and
no service manager (`--supervise`): one static binary, one port. New code (T-4522); it
replaces `dbrelay ws-serve` of Azathothas/ToolKit.

```sh
podportal serve --target vm=@/run/portal/vm.json --target host=127.0.0.1:2222 \
    --target-header X-Plane --token-header X-Lease-Token \
    --token-sha256-file /run/portal/token.sha256 --origin https://portal.example \
    --status-socket /run/portal/status.sock
podportal status --socket /run/portal/status.sock --json
podportal check-owner /run/portal/vm.json
podportal node --pair-file - --to 127.0.0.1:2222 --to-owner /run/portal/sshd.json --json
podportal connect --pair-file /run/portal/operator.json
```

`podportal man` has each flag, variable and exit code (`man/podportal.1`).

## A connection

1. The head of the request has 5 s, 16 KiB and 100 lines. At most 64
   connections with no token wait, apart from `--max-connections`; one more
   cuts the oldest one, which gets `crowded`.
2. The token and the `Origin` are checked together. Two answers come
   before them, as there is no token to check: `not_websocket` for a head that is
   too large or malformed, and `crowded`. They tell nothing of the sessions.
   A line that ends with a bare LF is malformed. After the token, an upgrade
   with `Transfer-Encoding`, a `Content-Length` or two `Sec-WebSocket-Key`
   fields is refused too: a proxy in front could read it another way. One
   `Content-Length: 0` passes, as an entry can add it.
3. `PATH/NAME` or the header of `--target-header` selects the target. The
   first target is the default. A path and a header that name two targets are
   refused.
4. A free slot is taken, the owner of the target is checked, the target is
   dialed, and the owner is checked again: all of it within 5 s. Then the
   upgrade is answered, and the first byte goes.
   With `--queue TIME` (off by default, one minute at most), a login that finds
   no free slot waits for one, before the 5 s. At most 256 wait. A slot that
   comes back goes to the oldest one, and a new login does not go in front. After
   TIME it gets `busy`. A client that leaves is out of the line, unless it sent
   bytes after its request. A login ahead waits in the same line at its first
   data. A stop refuses each one that waits, and a server that was replaced still
   serves them.
5. Each read of the target, at most 256 KiB, is one binary message. Each
   message of the client is one write. Both sockets have `TCP_NODELAY`.
6. The server pings each `--ping`, also while the target takes no bytes. A
   client that sends nothing for `--dead-after`, no pong either, is dead, and
   so is one that takes no bytes for 60 s. It gets the Close 1001 with the reason
   `client_dead`: a client that slept reads it when it goes on. When the server
   itself stood still, as on a machine that was paused, each client has its whole
   time again.
7. A target that acknowledges no byte for `--stall-after`, while bytes for it
   wait, ends the connection with the Close 1011. The default is two times
   `--dead-after`: 120 s. A guest whose disk is busy can stand still for
   minutes and then go on: give a longer time for it. "A target that stands
   still", below, has the details.
8. The end of one side ends the other. The bytes that came before the end
   go on for at most 5 s: after a Close of the client, the last bytes of the
   target still go out before the answer to the Close. The server then reads the
   socket of that client to its end, for 2 s at most, so that a late pong does not
   reset it.
9. At SIGTERM or SIGINT the port is free at once. Each connection goes on
   for `--drain` (7 days at most) and then gets the Close 1001. The process
   ends at most 3 s after the drain, and at once at a second signal.

## A connection ahead of a login

A login over a long line waits for TCP, TLS and the upgrade first. A client can
do them ahead and keep the connection for its next login.

1. The client asks with `?dial=lazy` in the query: `/ws/vm?dial=lazy`. The token,
   the `Origin` and the target name are checked as for each upgrade.
2. The `101` has the header `X-Podportal-Dial: lazy`. A server without the header
   (an older one, or one with `--max-ahead 0`) dialed the target already.
3. The connection waits in one of the places of `--max-ahead` (32). It holds no
   slot of `--max-connections` and nothing of the target. The server pings it, and
   a client that does not answer for `--dead-after` is dead.
4. The first byte of a message takes a slot, checks the owner and dials the
   target, within the 5 s of each dial. The message goes to the target whole. An
   empty message is no data. A target that speaks first is silent until then: the
   client must send first, as an SSH client can.

| Close | Reason | When |
| --- | --- | --- |
| 1001 | `ahead_over` | it waited for `--ahead-life` (30 minutes; 1 day at most) |
| 1001 | `the server stops` | a stop or a hand-over, at once: `--drain` is for sessions |
| 1013 | `busy`, `owner_changed` | at the first byte: a second try can work |
| 1011 | the code of another refusal | at the first byte |

After each of them the target has no byte of the client, so the client can send
the same bytes again on a new connection. One connection that waits costs 12 KiB
of memory, measured with 1000 of them; the buffers of the kernel come on top.

## A session that outlives its WebSocket

`--resume TIME` keeps a session for TIME after its WebSocket broke, for a client
that asks with `?session=new`: the connection to the target, and the
bytes that the client did not acknowledge. The client comes back with
`?session=resume`, and no byte is lost. A client that does not ask has a plain
connection. Give more TIME than the longest silence of the line. A program that
writes into the silence waits, and each end holds 4 MiB and its pipes at most.
`docs/portal-resume.md` has the upgrade, the session and the limits;
`crates/pod-dial` is a client.

## A target that stands still

* The buffers of the sockets take some MB first. The server reads the client
  in that time, and answers its pings. A session that sends little is thus not
  held at all, and never stalls.
* When the buffers are full, a write to the target waits. The server then takes
  no frame of the client, and the client gets no pong. The pings of the
  server go on. A client that counts each byte of the server as life can wait
  for the target and still notice a dead network.
* The time of `--stall-after` runs while a write waits. It starts again only
  when the target acknowledged a byte: the send queue of the socket
  (`SIOCOUTQ`) tells it. The room of the send buffer does not count. The server
  looks each second (at `--stall-after` under 8 s, eight times in it), so the
  end comes at most two looks late.
* A target that acknowledges slowly is not cut. A kernel acknowledges in parts
  of up to 1/16 of its receive buffer, which are about 450 KB for a buffer of
  7 MB. A target that reads less than one part in `--stall-after`, while more
  waits, counts as one that stands still. With `--stall-after 15m`, that is less
  than 0.5 KB/s.
* A system other than Linux does not tell what the target acknowledged. There
  the bytes that the send buffer takes count. The server tries the buffer at
  each look, so that it is full after some looks, and the time runs from there.
* A silent client is found in this time too. After a quarter of `--dead-after`
  with no byte of it, the server reads what it sent into memory. A client that
  then sends nothing for `--dead-after`, no pong either, is `client_dead`. Eight
  stopped clients with 7 to 11 MB each in the buffers of the kernel gave their
  slots back after 78 s at the latest, with `--dead-after 60s`.
* A client that lives answers a ping, or sends more bytes once there is room. It
  keeps its slot, however slowly it reads.
* A client whose network is gone acknowledges nothing. The kernel ends such a
  connection after `--dead-after` (`TCP_USER_TIMEOUT`), also while bytes wait for
  it. The server sees the end at its next ping, and the slot is free 5 s later.
* Each client is judged by itself. The memory for the bytes of all of them is
  12 MiB, and up to 384 MiB more where the host has it: a quarter of the free
  memory of the host and of the cgroup at most. The server reads one client after
  the other, each one to its end. When the memory is full, a client that ends
  gives its share to the next one. So with 12 MiB alone, many of them take some
  rounds of `--dead-after`. With no memory left, the server still finds a client
  that has nothing more to read.
* The server does not judge a client that it cannot read to its end: one that
  sent its Close or ended its stream, which owes no pong, and one that has more
  to read than the memory for it, 48 MiB for each client at most. Its slot is free
  after `--stall-after` at the latest.

## The replacement of a server

```sh
podportal serve ... --listen 0.0.0.0:8080 --status-socket /run/portal/status.sock --replace
```

1. The new server asks the old one at the status socket for its listener. The
   old one passes the descriptor (`SCM_RIGHTS`). Both have one socket with one
   backlog: no connect is refused, and no connection of the backlog is reset.
2. The new server accepts, takes the path of the status socket, and tells the
   old one. The old one stops its accepts, and answers each request that it
   accepted.
3. The old server stands by for 5 s, but only when the new one has the same path,
   token, token header, Origins and targets. When the new one dies in that time,
   the old one serves again, with its sessions and its status socket. Connects
   wait in the backlog until then, and none is refused. With another setting, or
   for a new server of an older version, the old one does not serve again: a
   token that the new server ended stays ended.
4. After that, or as soon as the new server ends normally, the old one ends its
   connections that wait ahead. It goes on for its own `--drain` and ends with the
   exit code 0.
5. Do not stop the old server first, and do not let another program start it
   again. `--supervise` does not.

* Servers can replace each other in less than 5 s. Each old one then stands by
  until the last one served for 5 s. When the last ones die, the last server that
  lives serves again, and no other one. At most four stand by, each one for a
  minute at most.
* When the new server ends before it serves, the old one goes on.
* The two never serve at the same time past the moment of the change: the kernel
  tells the old server of the death of the new one, by the end of the stream
  between them. A new server that hangs is not dead. The old one ends 10 s after
  the change then.
* The events of the log are `portal.handed_over` and `portal.serves_again`.
* The first SIGTERM or SIGINT to the old server after the replacement changes
  nothing: it ends already, and its connections keep their `--drain`. The log has
  `portal.drains`. The second signal ends it at once.
* With no server at the status socket, `--replace` does nothing. When the old
  server keeps its listener (it listens on another address, or it does not
  have this method), the log has `portal.not_replaced`, and the new server
  tries the port itself.
* `SO_REUSEPORT` is not used. It gives each server a backlog of its own, which
  the kernel resets at the close. It also lets each program of the same user
  bind beside the server, and take a part of the connections with their tokens.
* Only a program of the same user can replace the server: the status socket has
  the mode 0600, and each side checks the user of the other.
* An old server that hangs gives no answer. `--replace` alone gives up after 10 s,
  and the start ends with `port_in_use`. With `--kill-hung TIME` (10 minutes at
  most), a new server ends the old one with SIGKILL after TIME with no answer, and
  takes its port. The sessions of the old one end. The log has
  `portal.hung_ended`, and `status` has `hung_ended`.
* `--kill-hung` ends a process only when all of this holds, while a pidfd holds
  the process, so that no later process with its id can be meant: the kernel names
  it for the status socket (or it is the only one that passes the rest, when that
  socket takes no connection), it has the same start time before and after the
  wait, each of its user ids is the one of the new server, it holds each socket
  that listens at the address, its command line is `serve` with a
  `--status-socket` that leads to the same socket, and this socket and the
  listeners are the ones of before the wait. Else the start ends with
  `old_hangs` and the exit code 81, and no process ends. Linux 5.3 or newer.
* Two new servers can start at one time. The first one ends the old server, and
  the second one ends nobody: it asks the first one for the listener, or it ends
  with `port_in_use` or `old_hangs`.
* A machine that stands still for longer than TIME makes a good server look like
  one that hangs.
* `--wait-port TIME` (1 hour at most) waits for a port that another program
  has. The log has one line `portal.waits`. With no wait, and past it, the start
  ends with `port_in_use` and the exit code 75.
* Linux only. Another system has `--wait-port` alone.

## A supervisor

A container has no service manager. `--supervise` starts a small parent, which
starts the server again when it dies:

```sh
podportal serve ... --status-socket /run/portal/status.sock --supervise
```

* The parent holds a second descriptor of the listener, and accepts nothing. While
  no server runs, connects wait in the backlog, and none is refused. The logins
  that the dead server had are cut.
* It holds no token. A token of `PODPORTAL_TOKEN` goes to the server as its
  SHA-256, and the server reads the file of `--token-file`. The parent has no
  descriptor of a connection.
* The first pause is 50 ms. It doubles up to 5 s while servers die in less than one
  second. The log has `portal.starts_again` for each start.
* SIGTERM or SIGINT to the parent frees the port at once, and the server ends as
  after its own signal, with its `--drain`. The second one ends it at once. The
  parent ends with the exit code of the server. SIGHUP goes to both.
* A server that does not start ends the parent with its code, as without
  `--supervise`. A server that stops at a signal of its own, or whose setting is
  wrong at a later start (64 or 78), ends the parent too. A server that a signal
  ended, and that does not start again, gives 128 and the number of the signal.
* With `--replace`, the parent holds the streams of the servers that stand by too.
  When the new server dies, the parent starts it again, and the old one does not
  come back. After three such deaths in a row, each in less than a second, the
  parent leaves the port to an old server that stands by. The log has
  `portal.gives_up`.
* A server that is replaced ends, and so does its parent.
* SIGKILL to the parent leaves the server alone: it goes on, with `supervisor` null
  in its status. The next `--replace --supervise` gives it a parent again.
* `status` shows the server, with `supervisor` (the process id of the parent) and
  `starts_before` (the servers that the parent started before this one).
* The parent does not look whether the server answers. `--kill-hung` of a new
  server ends one that hangs.
* Linux only.

## The answers before the upgrade

The body is `{"error":"CODE","message":"one sentence"}`. No answer names a
secret, an address or a path of the host.

| Code | Status | When |
| --- | --- | --- |
| `forbidden` | 403 | the token or the `Origin` is wrong; the answer never says which one |
| `not_websocket` | 400 | the request is not an upgrade of version 13, it has a body or two keys, or its head is too large or malformed |
| `unknown_target` | 404 | no target has the path or the name |
| `busy` | 429 | each slot is taken, with `--queue` for its whole time, or 256 logins wait; the body has `open` and `limit`, and a header `Retry-After` |
| `ahead_full` | 429 | each place of `--max-ahead` is taken; the body and the header as for `busy` |
| `crowded` | 503 | 64 connections wait with no whole request, and this one was the oldest; a header `Retry-After` |
| `no_listener` | 502 | nothing listens on the port of the owner file |
| `foreign_listener` | 502 | another process holds a socket that listens on the port |
| `beyond_loopback` | 502 | a socket of the process listens on an address that is not the loopback |
| `owner_file_missing` | 502 | there is no owner file |
| `owner_file_bad` | 502 | the owner file cannot be read, is over 4 KiB or does not parse |
| `owner_changed` | 502 | the process ended, its start time is another one, its program was deleted or replaced, or the owner or its listening socket changed during the dial |
| `owner_unreadable` | 502 | `/proc/PID/fd` cannot be read (a process that is not dumpable, or another user's), the table of the sockets cannot, or the check did not end in time |
| `refused` | 502 | the dial failed |

## The node of a pair

`podportal node` is for a machine that no connection from outside can reach. It
connects to the relay of a pair (`docs/wire.md`, section 4) and gives each
session of an operator to one local target.

* The node gets its own part of the pair alone, on the standard input, in
  `PODPORTAL_PAIR` or in a private file: `relay`, `name`, `node_token` and
  `expires`. A machine that is taken over then holds no token of the operator,
  of the stop or of the owner.
* `--to-owner FILE` has the owner file of the target (below). It is read, and its
  process is checked, for each session, before the connect and after it. New
  values need no new pair and no new start.
* A session outlives a lost link for `--keep` (10 minutes). `--sessions` (16)
  bounds the ones that run and wait, with 4 MiB for each at most.
* All sessions of a pair share the one connection between the node and the relay.
  So many streams at once have the speed of one connection. For a bulk copy, make
  several pairs under one label and start one node for each, all with the same
  target. Give the streams to the pairs in turn.
* `--json` writes a line for each step: `ready`, `up`, `down` with why,
  `renewed` and `not_renewed`. Each one has `pair` and `expires`, the end of the
  pair now. `--status-file FILE` keeps `pid`, `pair`, `online` and `expires` in
  one file, which is replaced whole at each step.
* The node renews its pair. A pair with a fixed end keeps that end, and then the
  node ends with 77.

`podportal connect` carries one session on its standard input and output, as the
ProxyCommand of an SSH client. `docs/stdio-resume.md` has its promise: what the
bytes do over a lost link, and that each exit code but 0 and 74 moved no byte.
It reads its input while it connects, so that the first line of SSH saves a round
trip: a failure after that is 74, and its line has `cause=WORD;`. With
`--hold-stdin` it reads nothing before the node took the session, and a failure to
start has the code of its cause.

Both take the first one of `HTTPS_PROXY`, `https_proxy`, `HTTP_PROXY` and
`http_proxy` that is set, but for a host of `NO_PROXY`. The proxy can be
`http://`, `https://` or `socks5h://`, with Basic credentials. A password for an
`http://` proxy needs `--allow-cleartext-proxy-password`, as each host on the way
to the proxy can read it. `--ca-file`, else `SSL_CERT_FILE`, has the certificates
for the relay and for an `https://` proxy. No line names the relay, the proxy or
a token.

## The owner file

`{"port":2022,"pid":4242,"start":"1234567"}`: `start` is field 22 of
`/proc/PID/stat`, as text. Another field is passed over. The server reads
the file for each connection, so a supervisor that starts the process again
writes the new values, and the next connection works. Write a new file and
rename it over the old one: a file that is half written is
`owner_file_bad`.

`birth` is another name of `start`. A file with a process can have more proofs.
Each one must be true at each connection, else the code is `owner_changed`:

| The field | The proof |
| --- | --- |
| `"comm":"sshd"` | the name of the process (`/proc/PID/comm`). A process can change its own name, so this finds a mistake and no enemy |
| `"runs":["/PATH",...]` | the process runs the file that is at one of these paths now |
| `"root_has":{"at":"/PATH","is":"/PATH"}` | `at` in the root of the process (`/proc/PID/root`) is the same file or directory as `is` on this host: the mount of a guest or of a container. A link in that root goes on inside it |

A proof beside `exe` or `exe_sha256`, or one of another form, is
`owner_file_bad`. A proof that this user cannot read is `owner_unreadable`.

Two other forms name the program of the process, so a new process of the same
program needs no new file:

| The file | The process of the port |
| --- | --- |
| `{"port":2022,"exe":"/opt/x/router","uid":1000}` | it runs the file that is at the path now, and each of its user ids is `uid`. The path is absolute, and `uid` is necessary |
| `{"port":2022,"exe_sha256":"HEX"}` | its program has the SHA-256 (64 hex digits), at each path. Its user is the one of the server, or the one of `uid` |

* The program is the open file of the process (`/proc/PID/exe`), and not a word of
  its command line. A file that was deleted or replaced since the start of the
  process is another file: `owner_changed`, until the process starts again. With
  `exe_sha256`, only the bytes count.
* The process must hold each socket that listens on the port. One of another
  program or of another user is `foreign_listener`.
* A file with `pid` or `start` is of the first form. One with both `exe` and
  `exe_sha256` is `owner_file_bad`.
* Name no interpreter and no shell: each script of the user runs the same program.
* The check looks at the process of the last login first, and at each process of
  the host when that one is not the owner any more. The digest of a program is
  read one time, and again when the file changes. The first login after that waits
  for it: 0.08 s for 55 MB on a processor with SHA instructions. The whole dial has
  5 s. Each other login takes as long as with the first form, up to 1 ms more,
  with 300 more processes on the host.

The check runs before the connect and again after it, before a byte goes
either way: the process can end between the two, and another one can take its
port. The target must thus keep its listener after it accepted a connection.

The check reads the sockets that listen from `/proc/net/tcp` and
`/proc/net/tcp6`, one line at a time. Linux lists them before all others, so
no line of a connection is read but one. Each process proves
this order at its first check, with 8 listening sockets and 8 connections of
its own on the loopback, for the time of one read. On a kernel with another
order, such as gVisor, each check reads the whole table. A table with a line
that does not parse is `owner_unreadable`.

The check runs two times for each login: before the dial, and after it. In a row
of logins it costs 1.5 to 2 ms of processor time for both, with 5000 and with
80000 sockets on the host. `/proc/net/tcp` is read each time. What
`/proc/net/tcp6` said of a port holds for 10 s, as the kernel looks through all
its connections to end that table: 5 to 12 ms, which the first login after a
pause pays one time.

So a second listener, of IPv6, beside the target's own one on an IPv4 loopback
address can be told as `foreign_listener` or `beyond_loopback` 10 s late. It gets
no login in that time, whoever its user is: the server dials the IPv4 address,
and the kernel gives that connection to the IPv4 listener. A listener of IPv4,
one that ended, another process and another start are seen at once, and no
refusal comes from what is remembered.

With `SO_REUSEPORT`, two listeners can share one address, and the kernel gives
each one a part of the connections. The target must set the option, and the other
program too, and both must have the same user. Such a program can take a login:
the check refuses its listener, but one that opens and closes in the moment of the
dial can escape both looks. A target that does not set the option shares its address
with nobody.

The check is a second line of defence: a program of the same user can still
write the file. A target with a fixed address has no check.

## Memory

Computed from the sizes of the buffers, not measured:

| Part of one connection | Most |
| --- | --- |
| the read of the target | 256 KiB |
| the read of the client | 64 KiB |
| the message of the client: its buffer (up to two times `--max-message`), its copy, and the fragments before it | 4 times `--max-message` |

* The connections with no token: 64 with at most 20 KiB each. The program
  itself counts as 8 MiB, an estimate.
* The connections that wait ahead: 32 with at most 20 KiB each. With `--queue`,
  256 logins more, with 20 KiB each: 5 MiB.
* The clients that the server reads while their targets stand still: 12 MiB for
  all of them together. They take more only from memory that is free at that
  moment, a quarter of it and 384 MiB at most. The numbers here do not count it.
* 32 connections with the default `--max-message` of 1 MiB: 138 MiB, and
  160 MiB for the whole server. This is the worst case, when 32 clients with a
  token each send a message of 1 MiB in fragments at the same time.
* With `--resume`, two times as many connections count: as many sessions as
  `--max-connections` can be away, and their clients come back also to a full
  server. Each one adds 15 MiB: 4 MiB that the client did not acknowledge, their
  copy while a resume sends them again, 5 MiB that the target did not take, and the
  pipes of the layer.
* 32 connections with `--max-message 256KiB`: 42 MiB, and 64 MiB for the whole
  server.
* A client that sends messages of 32 KiB: less than 0.5 MiB for each
  connection.

At the start, the server compares its worst case with the memory limit of its
cgroup (cgroup2 or cgroup v1). When the limit is smaller, the log has one line
`portal.memory` with the value of `--max-connections` and the value of
`--max-message` that fit, each one alone. For a limit of 64 MiB they are 9 and
257 KiB.

**A smaller `--max-message` ends sessions.** A client that sends a larger
message gets the Close 1009. Lower it only when you know the largest message of
each client; else lower `--max-connections`.

The buffers of the kernel come on top. The server keeps the bytes that wait
unsent for a client at 256 KiB (`TCP_NOTSENT_LOWAT`).

## The status

`--status-socket PATH` is a control socket of `pod-control` with the mode
0600. The path can have any length, also past the 107 bytes of the address of a
Unix socket: each command goes there through an open file (`/proc/self/fd/N`), or
through a link in `/tmp` where there is no `/proc`. The file name has 240 bytes at
most, and a longer one ends the start with 64. A server up to v0.99.0 cannot be
replaced at a path of more than 107 bytes.

The methods `status`, `metrics` and `hand-over` answer. `hand-over` gives the
listener to a new server ("The replacement of a server"). `reload`, `drain` and
`stop` answer `unknown-method`: a signal stops the server.

The result of `status` is `Status`: `version`, `pid`, `since`, `listen`,
`limit`, `open`, `opened_total`, `ahead`, `ahead_limit`, `ahead_total`,
`away` and `resume_seconds` (the sessions whose client is away, and how long one
waits; `open` counts them too and can be over `limit`, and a login has a place while
`open` less `away` is under `limit`; a session that waits ahead counts in `ahead`
alone), `queued`, `queue_limit`, `queued_total` (the logins that wait for a slot now, the
most that can, and those that waited),
`hung_ended` (the process id of the old server that this one ended, or null),
`supervisor` and `starts_before` ("A supervisor"),
`refused` (each code with its count), `accepts_failed` (the accepts that
failed, as with no descriptor left), `draining`, `targets` (`name`,
`kind`, `open`, `last_error`, `last_error_at`) and `connections` (`id`,
`target`, `since`, `bytes_in`, `bytes_out`, `last_heard`). `ahead` counts the
connections that wait ahead, which are not in `connections`. `open` counts the
slots in use, with the connections that dial now. `bytes_in` goes from the
client to the target. `last_error` is the code of the last connection that the
target did not take, or `target_stalled`.

The server that starts last has the path. It puts its socket in the place of
the old one in one step. `status` then shows the new server, while the old one
ends its connections. A server that cannot make its socket writes `portal.no_status` and
goes on: the port alone decides whether it starts.

## The log

Each line is one JSON object of `schemas/log.v1.schema.json`, on the error
output or in `--log-file`. The events: `portal.up`, `portal.refused`,
`portal.ahead`, `portal.ahead_close` (with `why`), `portal.open` (with
`ahead`, the `id` of its `portal.ahead`, where it waited, and `resume` for a session
that outlives its WebSocket), `portal.away`, `portal.back` (with `away_seconds`), `portal.close`
(with `why`), `portal.accept_failed`, `portal.memory`, `portal.no_status`,
`portal.not_replaced`, `portal.hung_ended`, `portal.waits`, `portal.log_kept`, `portal.handed_over`,
`portal.serves_again`, `portal.starts_again`, `portal.gives_up`,
`portal.stopping` (with `replaced`), `portal.drains`,
`portal.down` and `portal.failed`. No line has a token or a header.
`portal.open` has `request_ms` (from the accept to the whole request),
`answer_ms` (from there to the `101`), `queue_ms` (the wait for a slot) and
`dial_ms` (the owner check and the dial). The time of a line has milliseconds.
The refusals of one code give at
most one line in 10 s, with their count, and so do the failed accepts. The
last count comes within 20 s, or at the stop. A thread of its own writes the
lines, and drops lines when 1024 wait.

`podportal` opens the file of `--log-file` again at SIGHUP. For logrotate:

```text
/var/log/podportal.log {
    weekly
    rotate 4
    postrotate
        pkill -HUP -x podportal
    endscript
}
```

| `why` | The end of a connection |
| --- | --- |
| `client_closed`, `target_closed` | that side ended first |
| `client_dead` | the client sent nothing for `--dead-after` (a quarter to a half longer while its target stands still, and some rounds longer with little memory), or took no bytes for 60 s |
| `client_lost`, `target_lost` | the socket of that side failed |
| `target_stalled` | the target acknowledged no byte for `--stall-after` |
| `client_broke_the_protocol` | a frame that RFC 6455 forbids |
| `message_too_large` | a message over `--max-message` |
| `stopped` | the server stopped |
| `client_away` | the client of a kept session did not come back within `--resume` |
| `away_full` | its client was away the longest when more sessions than `--max-connections` waited for theirs |
| `ahead_over` | it waited ahead for `--ahead-life` |

## API

| Item | What |
| --- | --- |
| `Settings`, `Settings::new(token, targets)`, `check`, `Bounds`, `MESSAGE_MOST`, `memory_most()`, `memory_over(limit)`, `Fits`, `entry_digest()` (a SHA-256 over what decides who gets in) | the settings of a server and the bounds that the command line does not set |
| `Portal::new(settings, notes)`, `serve(listener)`, `stop()`, `hand_over()`, `status()` | the server: the accept loop runs until its future is dropped, and `stop` ends the connections; `hand_over` is `stop` for a server whose listener another one has, and lets each accepted request have its answer |
| `Token::new(header, form, token)`, `Token::of_digest(header, form, digest)`, `opens(&request)`, `digest_hex()`, `Form` | the token: the server keeps its SHA-256 alone and compares in constant time |
| `Target::parse(text, remote)`, `To` | a target of `NAME=ADDR:PORT` or `NAME=@FILE` |
| `To::dial(limit)` | a connection to the target, with the check of its owner before and after the connect: for a node of a relay too |
| `Owner::read(file)`, `check()`, `By`, `Proof`, `Inside` | the owner file with its three forms and its proofs, and its check (Linux; `owner_unreadable` on another system) |
| `node::Local` (feature `node`) | a `Handler` of `pod_relay::reverse` whose sessions each take `To::dial` |
| `Code::{name, status, sentence, class}` | the answers |
| `Status`, `TargetStatus`, `ConnectionStatus` | the state, with serde |
| `Portal::started(Started)` | what the status shows of the start of the process |
| `OldServer::at(status, listen)` before the wait, `named(pid)`, `replaced()`, `end(limit)`, `HungEnded` | the end of an old server that hangs, with its proof (Linux) |
| `Note`, `Notes` | one line of the log for the sink of the caller |

The library reads no variable, prints nothing and starts no thread of its
own. Feature `cli`: the binary, with clap, `pod-manual`,
`pod-control` and `pod-hold` (the pass of a descriptor, Linux), and the feature
`node`. Feature `node`: `node::Local`, with `pod-relay`.

## From `dbrelay ws-serve`

| dbrelay | podportal |
| --- | --- |
| `-listen` | `--listen` |
| `-lease`, `-port`, `-pid`, `-birth` | `--target vm=@FILE`; the values are in the file, so a new process needs no new start |
| `-host-port`, `-host-pid`, `-host-birth`, `X-Dot-Plane: host` | `--target host=@FILE --target-header X-Dot-Plane` |
| `DBRELAY_TOKEN_SHA256`, `X-Dot-Lease-Token` | `PODPORTAL_TOKEN_SHA256` or `--token-sha256-file`, with `--token-header X-Dot-Lease-Token --token-form hex` |
| `DBRELAY_LEASE_TOKEN` | `PODPORTAL_TOKEN` or `--token-file`, with the same two flags |
| `-origin` | `--origin`, any exact origin, repeatable |
| 4 connections, `busy` | `--max-connections` (32), with the count and the limit in the body |
| `-uml`: the check of the mount and of the program of the guest's router | `root_has` and `runs` of the owner file |
| the name `sshd` of the process | `comm` of the owner file |

`dbrelay ws-dial` is `podportal node`:

| dbrelay ws-dial | podportal node |
| --- | --- |
| `-url`, `DBR_TOKEN` | the node's part of a pair, with `--pair-file -` or `PODPORTAL_PAIR` |
| `-pool 8` | none: one socket carries 64 sessions |
| `-ttl` | the end of the pair (`"ttl_s"` of `POST /v1/pair`) |
| `-lease`, `-port`, `-pid`, `-birth`, `-uml` | `--to-owner FILE`, or `--to ADDR:PORT` with no check |
| the exit code 3, a lost lease | 77 |

`python3 -I scripts/portal-compare.py --podportal EXE --dbrelay EXE`
measures both on one Linux host in alternation, in about a minute: the
latency of a one-byte echo, the throughput each way, the memory and the CPU
time.

`python3 -I scripts/portal-node.py PODRELAY PODPORTAL` measures the node and the
operator over a `podrelay`: the speed of one stream and of eight, and the memory
of 100 nodes that wait.

`python3 -I scripts/portal-login.py --podportal EXE` measures a login: the memory
of 1000 connections that wait ahead, the owner check with many sockets on the
host, and `ssh HOST true` with an sshd, direct and through the server.
