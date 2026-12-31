# The client of podportal: design

Entry: T-4573. State: 2026-12-29. The library is `crates/pod-dial`. The numbers
are of one consumer (n=10, Windows, 277 ms for one round trip of SSH), or marked
as an estimate.

## What it can win

| Login and `true` | ms |
| --- | --- |
| With a client in an interpreted language | 4250 |
| Without the start of its interpreter (950) | 3300, estimate |
| With a connection opened ahead and a small native program | 2420, measured |
| The marks, without and with one ahead | 2700 and 1800 |

**The client alone does not reach the marks.** SSH itself takes 2270 ms after its
first byte (8 round trips), and the entry in front of the server 920 ms. The rest
is fewer round trips in SSH, or a connection that stays (`podssh mux`: 300 ms).

## What it is

`pod-dial`, a library that `podssh mux` links as a kind of dial in its own
process. **There is no program of its own** (the ruling "poddial"): the client is
a native feature of podssh, and stock `ssh` and `scp` reach it through the Host
block of `podssh mux`.

One process of podssh has many machines. So each target is a value of its own, the
API is async, and nothing is global. The connection that waits is in the process
of its user: no other process keeps it, and there is no local socket.

* `Target::open` gives a byte stream. The WebSocket under it is not in the API.
* `Target::hold` keeps one connection ahead. It asks `?dial=lazy`, and keeps none
  where the `101` has no `X-Podportal-Dial: lazy`.
* A Close before the first byte of the target (`ahead_over`, `busy`, a hand-over)
  means that the target got nothing. The stream keeps the first bytes until then,
  at most 64 KiB, and dials one time again.

`crates/pod-dial/README.md` has the config, the command, the errors and the times.

## The decisions

| Question | Decision | Why |
| --- | --- | --- |
| Who gives the way out? | the caller: its `pod_ws::Way` | podssh has one dialer, one TLS context and one user agent for each road |
| Where does the secret come from? | a private file, or a command as a list of words | a sign-in belongs to the consumer. No shell, so no quoting, and no batch file on Windows |
| When does the command run? | for each dial, and one time more after a refusal; then not for 5 s to 5 minutes, and not while the server is out of reach | the secrets are wiped after the upgrade, so a process that waits holds none |
| Two targets of one config at one moment? | one run, whose result each one gets | two sign-ins at once can end each other |
| The user is signed out? | exit code 77 of the command: nothing runs it again before `Config::changed` | a target that comes back by itself would ask for ever |
| Who checks the right to a connection that waits? | the same command, at the interval that the caller gives | the library starts one kind of process. Each run for a dial is a proof too, for each target of the config |
| A connection that is lost with no word of the server? | dialed again for a client of SSH alone | its first bytes change nothing at a target that did not answer. Those of another protocol can |
| A target that stands still? | the stream waits for 15 minutes while the server pings, and ends after 60 s with no byte of the server | a guest whose disk is busy goes on after minutes. The pings of the server tell it from a dead network |
| How is `sent` known? | a ping goes behind the first message. The server answers it after it wrote that message to the target | `false` only where it is certain, and "not known" as a value of its own |
| A certificate authority of a company? | `ca_file` comes beside the roots of the caller | with the roots of the system alone, a proxy that signs TLS again fails. With the file alone, the way with no such proxy fails |
| The order of several ways to a machine? | podssh | `Error::other_way` says whether another way to the same target can work |

From `pod-relay` it takes nothing: its pair and its resumable layer need a node.

## What comes later

* **A session that goes on after a broken connection (T-4600).** The stream dials
  again with the id of the session and an offset, in the task that makes the one
  second dial now.
* **Several logins on one connection (T-4609).** `Target::open` gives a stream of a
  connection that is open already.

Both fit under `Target::open`: the caller has a stream of bytes and its end.

## Not built

A sign-in or a browser; a store of secrets; SSH itself; a port on the loopback; a
pool of more than one connection for a target; the order of the ways to a machine;
the keys of a host; PAC files and the proxy of the Windows settings.
