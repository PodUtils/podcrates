# pod-dial

The client of `podportal` (`crates/pod-portal/README.md`) as a library: a target
behind the server is a byte stream for the caller. New code (T-4573). Its user is
`podssh mux`, which has many machines in one process. There is no program of its
own (the ruling "poddial", `docs/decisions.md`).

```rust
// One config for each account. Its targets share the runs of its command.
let config = Arc::new(pod_dial::Config::read(Path::new("/home/me/portal.json"))?);
let events = Arc::new(|event: pod_core::Event| log(event.kind, &event.text));
let variables = Arc::new(|name: &str| std::env::var_os(name));
let route = pod_dial::Route { events, variables, ..pod_dial::Route::new(way, Trust::Default) };
let target = pod_dial::Target::new(config, "vm", route)?;
let held = target.hold();          // one connection ahead, until `held` is dropped
let stream = target.open().await?; // AsyncRead + AsyncWrite
```

`way` is the `pod_ws::Way` of the caller: its TLS context, its dialer with the
proxy (`HTTPS_PROXY` with a name and a password, `NO_PROXY`), and its user agent.

## The config

One JSON object in a private file (mode 0600, or an access list of the user
alone). It names the secrets and has none. A path that is not absolute starts at
the directory of the file.

```json
{
  "url": "wss://portal.example/ws",
  "origin": "https://portal.example",
  "ca_file": "company.pem",
  "headers": {"X-Token": {"file": "token"}},
  "command": {
    "run": ["/usr/bin/python3", "credentials.py", "account-7"],
    "headers": ["Cookie"],
    "variables": ["HTTPS_PROXY"],
    "limit_seconds": 20,
    "proof_seconds": 300
  }
}
```

| Key | What |
| --- | --- |
| `url` | the server with its path, and no query. `ws://` goes to the loopback alone: `localhost` and `x.localhost` are `127.0.0.1`, then `::1`, with no resolver and no proxy |
| `origin` | the header `Origin` |
| `ca_file` | a PEM file whose certificates come beside the roots of the caller. Not every user of the host may write it or its directory |
| `headers` | each secret header with its private file of one line, read for each dial |
| `command.run` | the absolute path of a program and its words. No shell, and no batch file. Each user of the host can see the words in the list of the processes: put no secret there |
| `command.headers` | the headers that the command gives, each time |
| `command.variables` | variables that the command gets beside the usual ones (`PATH`, `HOME` and the other places of the user and the system) |
| `command.limit_seconds` | the time of one run: 20, and 300 at most |
| `command.proof_seconds` | the caller has a check of the right to a connection that waits: the command runs again after this time, and its success is the proof, for each target of the config. None: no check |

## The command

It runs for each dial, with no window, no input and a short list of variables. Its
output is `{"headers": {"Cookie": "..."}}`, 64 KiB at most. One with more output,
or with more than 1 MiB of errors, is ended.

| `POD_DIAL_FOR` | The run |
| --- | --- |
| `dial` | the headers of a dial |
| `refused` | the server refused the headers of the run before (401, 403, or a redirect to a sign-in): give new ones. It comes one time for each dial |
| `proof` | a connection waits: is it still right to use it? The output is not read |

| Exit code | The error |
| --- | --- |
| 0 | none |
| 75 | `credentials`, 75: try again later |
| 77 | `signed_out`, 77: **the command does not run again before `Config::changed()`** |
| other | `credentials`, 77 |

* The last line of its error output is `Error::said()`, with no control character
  and 300 bytes at most. Do not write a secret there.
* The targets of one `Config`, and of its clones, never run it two times at one
  moment. A caller that comes meanwhile gets the result of the run that goes on.
* When the last caller gives up, the run ends, with each program that it started
  (its process group, or its job on Windows). A program that made a group or a
  session of its own stays.
* On Unix, the program does not run while each user of the host can write it, its
  directory, or the directory of the config. The look comes before each run.
* After a dial that did not reach the server, the next one looks for the server
  first. A host with no network does not run the command again and again.

## A refusal

The server can refuse the headers of the run `refused` too, or those of the files.
Then each dial of this target gets the same error for 5 s, with no run and no
dial. The time doubles with each refusal, to 5 minutes. `Error::wait()` is what is
left of it.

`Config::changed()` ends this time, and the word "signed out". Call it when the
user signs in or out, and when the user asks for a try now. It also closes each
connection that waits: it can be one of the sign-in before.

## A connection ahead

`Target::hold` asks the server for a connection that waits (`?dial=lazy`), and
keeps none where the server dials at once. `Target::open` takes it, and the next
one is opened. Two callers never get one connection.

* **Who gets it.** Nobody gets a connection on which the server was silent for
  `Ahead::silent` (60 s), that waited through a sleep of the host, whose last
  proof is older than two times `proof_seconds`, or that was opened before the last
  `Config::changed()`. `open` then dials.
* **Signed out.** When the command says so to one target, the connections of all
  targets of the config are closed.
* **Its renewal.** A new connection takes its place after `Ahead::renew` (24
  minutes), as `podportal` ends one after 30.
* **A failure** that can pass is an event, and the dial comes again after 1 s to
  30 s, or after `Retry-After`, 5 minutes at most. Another one ends `Held::ended`
  with its error.
* **A connection that ends after `open` and before the first byte of the target**
  is replaced inside the stream: one more dial, and the first bytes again, 64 KiB
  at most. It is done when the server says that it did not reach the target. When
  the server says nothing, it is done for a client of SSH alone (its first bytes
  start with `SSH-`), as those bytes change nothing at a target that did not
  answer.

`Held` and `Stream` each have one task on the runtime of the caller. A drop ends
it: that of a stream when its last bytes went, or 5 s after the last one that did.

## An open stream

* The server pings each 20 s, also while its target takes no bytes. This end pings
  after 20 s of silence. A server that is silent for `Route::idle` (60 s) is dead:
  the stream ends with `lost`. The look comes each 5 s. The time in which the
  caller takes no bytes does not count, and after a sleep of the host the server
  gets its whole time again.
* A target that takes no bytes holds a write for `Route::stall` (15 minutes) at
  most. The server has its own time for that (`--stall-after`), and its Close
  says `target_stalled`.
* A server started with a `--ping` of more than 60 s needs a longer `Route::idle`:
  while an upload waits, no answer to a ping of this end comes.
* A plain WebSocket has no half-close. After the end of the caller's side, the bytes of
  the target still come for 5 s.

## A broken WebSocket

With a server that has `--resume`, a stream goes on after a broken WebSocket: the
library dials again, proves the session, and each side sends the bytes that the
other one did not get. The caller sees a pause. `docs/portal-resume.md` has the
rules of the server.

* It is asked for when `Route::resume` is true, the default. A server with no
  `--resume` gives a plain connection.
* The tries go on for as long as the server keeps the session, with a pause of 5 s
  at most. Each one runs the command, but not while the server is out of reach. The
  events are `dial.away` and `dial.back`.
* A caller that judges a silent connection asks `End::resumes()`: such a stream is
  not gone, and it ends by itself. `End::away()` says since when it waits, and until
  when. It does so 30 s after the last byte, and not before.
* A refusal (`signed_out`, `forbidden`, the page of another network) does not end the
  stream, as its command still runs: the tries go on, and `dial.refused` says why. A
  new sign-in with `Config::changed()` saves it. A stop of the server ends it.
* The drop of the stream ends the session at the server, 10 s later at most.
* It costs no round trip: the first bytes of the caller, 16 KiB at most, go with the
  opening of the session when they come within 20 ms after `open`.
* The end of the caller's side ends that direction alone: the target sends on for as
  long as it wants.
* A dead network is found after 30 s here, whatever `Route::idle` is.
* While the stream waits, a write of the caller waits too, once 4 MiB and the pipes are
  full. It does not fail. `docs/portal-resume.md`, "A line that stands still", has the
  rule for a program that writes.

## The errors

| Code | `class()` | Words |
| --- | --- | --- |
| 64 | `Usage` | `usage`, `unknown_target`, `not_websocket` |
| 69 | `Unavailable` | `no_listener`, `refused`, `foreign_listener`, `beyond_loopback`, `owner_file_missing`, `owner_file_bad`, `owner_unreadable`, `http` |
| 75 | `TempFail` | `busy`, `ahead_full`, `crowded`, `owner_changed`, `network`, `http`, `lost`, `closed`, `credentials` |
| 77 | `Refused` | `forbidden`, `sign_in`, `signed_out`, `credentials`, `proxy_refused` |
| 78 | `Config` | `config`, `tls`, `not_ahead` |

* `again()`: the same call can work later with nothing changed. `wait()` is the
  `Retry-After` of the server.
* `other_way()`: another way to the same target can work now. It is false for
  `usage`, and for `no_listener`, `refused`, `foreign_listener` and
  `beyond_loopback`: each way ends at the same target.
* `sent()`: `No` when no byte of the caller reached the target, for certain; `Yes`
  when the server wrote bytes to the connection of the target; `Unknown`
  otherwise. It is `No` for each error of `open`.
* `Error::of` finds the error in the `io::Error` of a stream. `Stream::end` gives
  it to a caller that gave the stream away.

## The events

`dial.proxy`, `dial.dialed`, `dial.waiting`, `dial.taken`, `dial.renewed`,
`dial.lost`, `dial.failed`, `dial.refused`, `dial.again`, `dial.away`, `dial.back`
(the module `event`). Each
text starts with the name of the target. No event, no error and no `Debug` has a
secret or the password of a proxy.

## The secrets in memory

They are read for each dial and wiped after the upgrade: a connection that waits
holds none (`tests/wipe.rs` searches each freed block). The buffers of the system
are outside of this: on Windows, tokio reads the output of a program through a
buffer of its own.

Behind `ws://127.0.0.1:PORT`, another user of the host can listen when the server
is gone, and gets the headers of the next dial. Use it on a host with one user.

## API

| Item | What |
| --- | --- |
| `Config::{read, parse, shown, changed}` | the config, and the word that something changed for the user (a sign-in, a sign-out) |
| `Route { way, trust, events, variables, limit, idle, stall, resume, ahead }`, `Route::new(way, trust)` | what the caller brings. `limit` (20 s) bounds each step of a dial; `idle` (60 s) ends a stream on which the server is silent; `stall` (15 minutes) bounds a write; `resume` (true) asks for a session that outlives its WebSocket |
| `Ahead { silent, renew }` | the times of a connection that waits |
| `Target::{new, name, open, dial, hold}` | a target; `dial` takes no connection that waits. A drop of the future of `open` or `dial` leaves nothing behind |
| `Held::ended()` | why no connection can be kept |
| `Stream`, `Stream::end()`, `End::{get, resumes, away}` | the bytes, and how they ended; whether the stream goes on after a broken WebSocket, and since when and until when it waits for a new one (`Away`). A caller does not end a stream that resumes for its silence |
| `Error::{word, class, exit_code, again, other_way, sent, said, signed_out, wait, stage, of}`, `Sent::known()` | the errors |
| `KEPT` | the most first bytes of a second dial |
