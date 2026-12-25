# pod-portal

A server of plain WebSockets (RFC 6455) that copies each one to a TCP
target that its start names, and the binary `podportal`. TLS ends in front
of it, at the entry of a platform or a reverse proxy. It needs no root and
no service manager: one static binary, one port. New code (T-4522); it
replaces `dbrelay ws-serve` of Azathothas/ToolKit.

```sh
podportal serve --target vm=@/run/portal/vm.json --target host=127.0.0.1:2222 \
    --target-header X-Plane --token-header X-Lease-Token \
    --token-sha256-file /run/portal/token.sha256 --origin https://portal.example \
    --status-socket /run/portal/status.sock
podportal status --socket /run/portal/status.sock --json
podportal check-owner /run/portal/vm.json
```

`podportal man` has each flag, variable and exit code (`man/podportal.1`).

## A connection

1. The head of the request has 5 s, 16 KiB and 100 lines. At most 64
   connections with no token wait, apart from `--max-connections`; one more
   cuts the oldest one.
2. The token and the `Origin` are checked together. One answer alone comes
   before them: `not_websocket` for a head that is too large or malformed,
   which has no token to check. It tells nothing of the state of the server.
3. `PATH/NAME` or the header of `--target-header` selects the target. The
   first target is the default. A path and a header that name two targets are
   refused.
4. A free slot is taken, the owner of the target is checked, the target is
   dialed, and the owner is checked again: all of it within 5 s. Then the
   upgrade is answered, and the first byte goes.
5. Each read of the target, at most 256 KiB, is one binary message. Each
   message of the client is one write. Both sockets have `TCP_NODELAY`.
6. The server pings each `--ping`. A client that sends nothing for
   `--dead-after`, no pong either, is dead, and so is one that takes no bytes
   for 60 s. While the target takes no bytes the client is not read, and its
   silence does not count.
7. A target that takes no byte for `--stall-after`, while bytes for it wait,
   ends the connection with the Close 1011. The default is two times
   `--dead-after`: 120 s. A guest whose disk is busy can stand still for
   minutes and then go on: give a longer time for it. The client gets no pong
   while the target takes nothing, so a client with a limit of its own can
   leave first.
8. The end of one side ends the other. The bytes that came before the end
   go on for at most 5 s: after a Close of the client, the last bytes of the
   target still go out before the answer to the Close.
9. At SIGTERM or SIGINT the port is free at once. Each connection goes on
   for `--drain` and then gets the Close 1001. The process ends at most 3 s
   after the drain, and at once at a second signal.

## The answers before the upgrade

The body is `{"error":"CODE","message":"one sentence"}`. No answer names a
secret, an address or a path of the host.

| Code | Status | When |
| --- | --- | --- |
| `forbidden` | 403 | the token or the `Origin` is wrong; the answer never says which one |
| `not_websocket` | 400 | the request is not an upgrade of version 13, or its head is too large or malformed |
| `unknown_target` | 404 | no target has the path or the name |
| `busy` | 429 | each slot is taken; the body has `open` and `limit`, and a header `Retry-After` |
| `no_listener` | 502 | nothing listens on the port of the owner file |
| `foreign_listener` | 502 | another process holds a socket that listens on the port |
| `beyond_loopback` | 502 | a socket of the process listens on an address that is not the loopback |
| `owner_file_missing` | 502 | there is no owner file |
| `owner_file_bad` | 502 | the owner file cannot be read, is over 4 KiB or does not parse |
| `owner_changed` | 502 | the process ended, its start time is another one, or the owner changed during the dial |
| `owner_unreadable` | 502 | `/proc/PID/fd` cannot be read (a process that is not dumpable, or another user's), the table of the sockets cannot, or the check did not end in time |
| `refused` | 502 | the dial failed |

## The owner file

`{"port":2022,"pid":4242,"start":"1234567"}`: `start` is field 22 of
`/proc/PID/stat`, as text. Another field is passed over. The server reads
the file for each connection, so a supervisor that starts the process again
writes the new values, and the next connection works. Write a new file and
rename it over the old one: a file that is half written is
`owner_file_bad`.

The check runs before the connect and again after it, before a byte goes
either way: the process can end between the two, and another one can take its
port. The target must thus keep its listener after it accepted a connection.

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
* 32 connections with the default `--max-message` of 1 MiB: 138 MiB, and
  147 MiB for the whole server. This is the worst case, when 32 clients with a
  token each send a message of 1 MiB in fragments at the same time.
* 32 connections with `--max-message 256KiB`: 42 MiB, and 51 MiB for the whole
  server.
* A client that sends messages of 32 KiB: less than 0.5 MiB for each
  connection.

At the start, the server compares its worst case with the memory limit of its
cgroup (cgroup2 or cgroup v1). When the limit is smaller, the log has one line
`portal.memory` with the value of `--max-connections` and the value of
`--max-message` that fit, each one alone. For a limit of 64 MiB they are 12 and
358 KiB.

**A smaller `--max-message` ends sessions.** A client that sends a larger
message gets the Close 1009. Lower it only when you know the largest message of
each client; else lower `--max-connections`.

The buffers of the kernel come on top. The server keeps the bytes that wait
unsent for a client at 256 KiB (`TCP_NOTSENT_LOWAT`).

## The status

`--status-socket PATH` is a control socket of `pod-control` with the mode
0600 and the tier `read`: `status` and `metrics` answer, and the methods
that change a program are not there. The result of `status` is `Status`:
`version`, `pid`, `since`, `listen`, `limit`, `open`, `opened_total`,
`refused` (each code with its count), `accepts_failed` (the accepts that
failed, as with no descriptor left), `draining`, `targets` (`name`,
`kind`, `open`, `last_error`, `last_error_at`) and `connections` (`id`,
`target`, `since`, `bytes_in`, `bytes_out`, `last_heard`). `open` counts the
slots in use, with the connections that dial now. `bytes_in` goes from the
client to the target. `last_error` is the code of the last connection that the
target did not take, or `target_stalled`.

The server that starts last has the path. It puts its socket in the place of
the old one in one step, so that a new version can start as soon as the old one
freed the port. `status` then shows the new server, while the old one ends its
connections. A server that cannot make its socket writes `portal.no_status` and
goes on: the port alone decides whether it starts.

## The log

Each line is one JSON object of `schemas/log.v1.schema.json`, on the error
output or in `--log-file`. The events: `portal.up`, `portal.refused`,
`portal.open`, `portal.close` (with `why`), `portal.accept_failed`,
`portal.memory`, `portal.no_status`, `portal.stopping`, `portal.down` and
`portal.failed`. No line has a token or a header. The refusals of one code give
at most one line in 10 s, with their count, and so do the failed accepts. A
thread of its own writes the lines, and drops lines when 1024 wait.

| `why` | The end of a connection |
| --- | --- |
| `client_closed`, `target_closed` | that side ended first |
| `client_dead` | the client sent nothing for `--dead-after`, or took no bytes for 60 s |
| `client_lost`, `target_lost` | the socket of that side failed |
| `target_stalled` | the target took no bytes for `--stall-after` |
| `client_broke_the_protocol` | a frame that RFC 6455 forbids |
| `message_too_large` | a message over `--max-message` |
| `stopped` | the server stopped |

## API

| Item | What |
| --- | --- |
| `Settings`, `Settings::new(token, targets)`, `check`, `Bounds`, `MESSAGE_MOST`, `memory_most()`, `memory_over(limit)`, `Fits` | the settings of a server and the bounds that the command line does not set |
| `Portal::new(settings, notes)`, `serve(listener)`, `stop()`, `status()` | the server: the accept loop runs until its future is dropped, and `stop` ends the connections |
| `Token::new(header, form, token)`, `Token::of_digest(header, form, digest)`, `opens(&request)`, `Form` | the token: the server keeps its SHA-256 alone and compares in constant time |
| `Target::parse(text, remote)`, `To` | a target of `NAME=ADDR:PORT` or `NAME=@FILE` |
| `Owner::read(file)`, `check()` | the owner file and its check (Linux; `owner_unreadable` on another system) |
| `Code::{name, status, sentence, class}` | the answers |
| `Status`, `TargetStatus`, `ConnectionStatus` | the state, with serde |
| `Note`, `Notes` | one line of the log for the sink of the caller |

The library reads no variable, prints nothing and starts no thread of its
own. Feature `cli`: the binary, with clap, `pod-manual` and `pod-control`.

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
| `-uml`: the check of the mount and of the program of the guest's router | none: the owner file has the process id and the start time |
| the name `sshd` of the process | none, for the same reason |

`python3 -I scripts/portal-compare.py --podportal EXE --dbrelay EXE`
measures both on one Linux host in alternation, in about a minute: the
latency of a one-byte echo, the throughput each way, the memory and the CPU
time.
