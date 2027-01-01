# pod-core

The bottom crate of podcrates. Each other crate shares these parts, and
this crate depends on no other pod crate.

## API

| Module | What |
| --- | --- |
| `dial` | `Target` (a name and a port, or an address), `Dial` (a way out: `label`, `proxy_label` (the proxy that a dial of a target goes through, for a line that blames a proxy; the default is none), `dial`, `dial_http` (a request of `http://`; the default is `dial`), `dial_addrs`, `names_inside`, `carries_udp` (false when the way knows that it carries no UDP; a wrapper gives the answer of its way; the default true lets `datagrams` decide), `datagrams` (a way with no UDP fails with `Unsupported`, a refusal of a policy with `Policy`, each other class is for now), `datagrams_to` (the datagrams of a flow to a target and the addresses to send to: a way that resolves a name resolves it there; the default opens `datagrams` for an address and refuses a name with `Unsupported`; `UdpFlow` is its result)), `Resolve` (`resolve_from` with the order of its sources, `pinned`, `note_dialed`), `Found` (the addresses, their source, and `more` when a source after it may give more), `SOURCE_WAIT` (the time of a source with more after it in the race of addresses), `Connected` (the stream, its addresses, and `reset`: the call `ResetWhenSent` that ends the stream with a reset after its bytes, for a way that has it), `BoxedIo`, `BoxFuture` |
| `datagrams` | `Datagrams` in the shape of the UDP socket of quinn and noq, `SystemDatagrams`, `send_to`, `recv_from` |
| `failure` | `Failure` with its `Stage` (where the path broke) and its `Class` (what a caller can do); `Failure::said`: a text that says its typed cause in its own words, so that `chain` does not name the cause again |
| `event` | `Event` (a line for the user), `Events`, `Observer` (the count of decisions), `Report` |
| `abort` | `AbortOnDrop`: a guard that aborts its tokio task when it drops (`new`, `into_inner`) |
| `stop` | `Stop`: the planned stop of a server's sessions (`socket`, `live`, `stopping`, `run(limit)`: tell each session, then wait for each end); `Socket`: one session, counted while it lives (`stopped`, `stopping`) |
| `metered` | `Metered`: a stream that counts its bytes and signals at a limit |
| `prefixed` | `Prefixed`: the bytes that a reader took to decide (a head, a version line), then the stream; writes go to the stream (`new`, `put_back`, `unread`, `get_ref`, `into_parts`) |
| `deny` | `DenyList`: the denies of a way out, each with the name of its rule (`fixed()`: the fixed nets and names; `embedded_v4()`: the IPv4-mapped net `::ffff:0:0/96` under `fixed:mapped` and the NAT64 nets `64:ff9b::/96`, `64:ff9b:1::/48` under `fixed:nat64`, denied whole; `host_addresses`, `add`, `parse`, `read`, `extend`, `check_ip`, `check_name`, `check_host`); `Net`, `NameRule`, `check_port`, `plain`; `Host`, `parse_host`, `Bad`: the strict read of a host (one spelling of each address, a name in lower case). `check_ip` checks an address as it is, in its plain form and as the IPv4 address inside a mapped, compatible, NAT64 or 6to4 address. `pod-broker` re-exports it as `pod_broker::deny`; `pod-proxy` takes a `DenyList` as a `Screen` |
| `files` | the private files of a program and of a user: `App` (its name and its variable), `places_from`, `candidate_dirs_from`, `chosen_from`, `Places` with the places passed over in another user's tree, `store_file_in_first`, `load_file_from`, `read_private`, `read_own` (and `read_own_bytes`; the `_with` forms take a `Hint`: `Hint::None` ends the refusal of a link or a pipe with no hint at `<(...)`), `read_secret`, `read_public` and `read_public_text` (a file that a user names and that others may read: one open with no wait, a regular file under a bound, a link followed), `open_closed` (the open regular file of this user that others may not change, or not read either), `create_private`, `create_new_private`, `private_dir` (closed to others; a directory of another user is refused), `own_dir` (as `private_dir`, and on Windows closed to the administrators too), `dir_owner` and `file_owner` (`Whose`: `Ours`, `Theirs`, and on Windows `Nobody` or `Unclear` where the group of the administrators is the owner), `safe_name`, a new temporary path with a random name, never a path that is there (`new_temp_dir`: mode 0700; `new_temp_file`: mode 0600), the owners and the access lists of Unix and Windows (on Windows also `closed_but_for`, `create_new_like`, `owner_of_pipe`, `sid_of_account`); the home of a uid in the user database of the host: `entry_home(uid)` (Unix: `/etc/passwd`, of which the first 16 MiB are read, and on macOS the directory of the system first) and `passwd_home(text, uid)` (the first usable entry in the text of a passwd file); a Unix socket with its mode from the first instant at a path of any length, also past `sun_path`: `bind_staged`, `connect_unix` (within a time, as a server that takes no connection makes a connect wait), `peer_ids`, and `socket_answers` (3 connects 50 ms apart, so that a listener that a forked child holds until its exec is stale); the atomic replace of a file at any path: `replace`, `Replace`, `Mode`, `Commit`, `Failed`, `Step`, `replace_private` ("The replace of a file", below) |
| `entropy` | `Entropy`, `OsEntropy`, `NoRandom`: the random source, which a test can plant |
| `http1` | the head of an HTTP/1.1 message, with no I/O and no tokio ("The head of HTTP/1.1", below): `Bounds` (`bytes`, `lines`, `crlf`: a bare LF is malformed; `DEFAULT`: `MAX_HEAD`, 16 KiB, and either line end), `find_request`, `head_bounds`, `crlf_head_end`, `find`; `parse_request`, `Request` (`header`, `has`, `has_token`), `RequestError` (`status`); `parse_head`, `parse_status_line`, `Head`, `Framing::of`, `keeps`; `request_head`, `response_head`, `reason`, `refusal`, `answer`, `established`; `Exact` and `read_head_exact`: a head read one byte at a time, and not a byte further; `parse_content_range`, `Span`: a `Content-Range` (RFC 9110, section 14.4), the one parse of `pod-guest` and `pod-incus` |
| `listen` | `Listen` (`Tcp`, `Unix`): the address where a local server listens; `parse` reads `unix:PATH` (`unix:///tmp/x` is `/tmp/x`), `tcp://ADDR:PORT`, `tcp:ADDR:PORT` or `ADDR:PORT` (a bad form is `Host`, `Usage`), and `Display` writes `unix:PATH` or `tcp://ADDR:PORT`. `pod-warp` re-exports it as `forward::Listen` |
| `lock` | `FileLock` (`try_lock`, `try_lock_existing`, `lock_within`, `lock_until`, `try_lock_open_to_readers`, `lock_open_to_readers_within`, `path`, `mode`, `file`) and `Mode`: an advisory lock of a file for the life of a value, `flock(2)` on Unix and `LockFileEx` on Windows, with no link at the last component, close-on-exec, an unlock at the drop (a copy of the descriptor in a child before its exec does not keep the lock), and a bounded wait whose refusal names the file. A lock open to readers is of a file that other programs read (`known_hosts`): it makes no file, and on Windows it covers one byte past any end of the file, so no read is refused |
| `backoff` | `backoff(retry)`, `CONNECT_TIMEOUT`; `with_retry_wake` and `retry_pause`: a program that knows that the network of the host is back ends the pause of its node early (`pod_relay::reverse::run`, `pod_derp::far::serve_roaming`) |
| `clock` | `Clock` (the monotonic time and the wall clock, which a test can plant), `SystemClock`, `ManualClock`; the hint of a refused certificate, HTTP dates, the wait of a `Retry-After` (`retry_after_secs`, `retry_after`), `utc_minutes`, `rfc3339` |
| `text` | `one_line`, `multi_line`: text of a peer, safe to print; `plain`, `io_words(&io::Error)`: the words of the system with no ` (os error N)`, for a line that a user reads (T-1421); `file_words(&path, &io::Error)`: "no such file", "the directory DIR does not exist", or `io_words`, for a file that a flag or a setting names (T-1517) |
| `names` | the checks of a host, a target and a node name: `check_node_name` gives `NameError` (`Empty`, `Long(n)`, `First(c)`, `Upper(c)`, `Char(c)`; its `Display` is the cause as a clause), `check_named(name, what)` the refusal as a sentence, `NODE_NAME_MOST`, `NODE_NAME_RULE` (the rule in words) |
| `number` | `Rule` (`new`, `needs`), `Kind` (`Whole`, `Bytes`, `Milli`), `Edge` (`Bad`, `Low`, `High`), `parse`, `line`, `check`, `value`, `show`: one bounded parser of a number that a flag or a variable takes, with no sign, space or exponent, no wrap and no clamp, and one refusal line that names the flag, the range and the value (T-1673) |
| `profile` | `Profile` (`name`, `bandwidth`, `latency`, `loss` per mille, `jitter`, `outage`, `reconnect`; `DEFAULT`, `DEGRADED`, `ALL`, `named`, `check`, `send_time`, `record_time`, `round_trip`, `timeout`, `beat`, `fit`), `ProfileError`, `RECORD_HOLD`, `HANDSHAKE_BYTES`: the road of a link that the user selects, from which each timeout of a link and of a session comes. No timeout is less than the time of one record, and a dead time is more than the longest outage. `DEFAULT` gives the values of each crate with no profile |
| `url` | the URL that a guest prints for its loopback, put onto an external base URL (a `url_command`): `first_url(text)`: the first `http://` or `https://` URL, with its end by RFC 3986; `is_loopback_url`: the host is `localhost`, `127.0.0.0/8` or `::1` (the strict read of `deny::parse_host`; user information is never loopback); `rewrite_loopback(found, base)`: a loopback URL takes the scheme, the host and the port of `base`, then the path of `base` as a prefix (trailing slashes dropped), the path of `found`, the queries of `base` and `found` joined with `&`, and the fragment of `found`; a URL that is not loopback comes back as it is (`Cow::Borrowed`); `from_output(text, base)`: both steps, `None` for a text with no URL; `BaseError` (`Scheme`, `Authority`): a bad base is refused at once, and no error holds the text of a URL (a query can hold a token) |
| `sockmark` | the carrier mark of a process: `set(N)` (`SO_MARK`) and `set_device(DEV)` (`SO_BINDTODEVICE`) once at the start; `apply(socket)` before a connect or a first send, `tcp_connect(addr)`. The TCP dial of `pod-proxy`, `SystemDatagrams` and the UDP socket of a `pod-quic` endpoint use it, so a tunnel that is also the router of its host keeps its carrier out of its own tunnel (`fwmark N lookup main`). Linux only |
| `sockopt` | `shut_needs_no_limit`: the `EINVAL` of a socket option on a socket that the peer shut (macOS) is no failure, as a read of it cannot wait |

A crate of podcrates prints nothing and reads no variable: it takes a
`Dial`, a `Resolve` and a `Report` from its caller, and returns a
`Failure`.

## The line of a failure

* `Failure::text` is the step of one layer alone: "opening the
  connection", "reading /etc/pod.toml". The words of the cause are not in
  it.
* A line for a person is `Failure::chain`: the text and the words of each
  cause, each one time. A walk of the sources (`failure::joined`,
  anyhow's `{:#}`) gives the same line for a failure that keeps this rule.
* Do not show `text` alone. For example, a dial of `pod-proxy` that a proxy
  refused with 407 has the text "opening the connection", and its chain
  is "opening the connection: the proxy P refused CONNECT T: 407 ...".
* A layer that says the words of its cause in its own text makes the
  failure with `Failure::said`, so that `chain` does not name the cause
  again.

## The head of HTTP/1.1

`http1` is the one parser and writer of a head of HTTP/1.1 in podcrates. A reader of a crate reads bytes into a buffer and gives them to it; `pod_proxy::http` holds the readers on tokio (`read_request`, `read_request_within`, `read_head`, `read_head_in`, `read_head_exact`).

* A request head: a line ends with CRLF or a bare LF, and empty lines before the request line are passed over. A control byte in a line (but a tab), a bare CR, a space before a colon, a folded line and a request-target that is not visible ASCII are refused with 400; another version of HTTP with 505; a head past its `Bounds` with 431.
* A header name is in lower case. A value loses only the spaces and tabs around it: `Authorization` keeps its credential as the client sent it.
* A response head: lines end with CRLF; a line with no colon is passed over; the reason phrase is made one line of safe text.
* A written head refuses a part with CR, LF or NUL.
* `Exact` and `read_head_exact` take a head of at most `max` bytes, its empty line with them, and no byte after it.

## The replace of a file

`pod_core::files::replace` is the one atomic replace of a file at a path
that the caller names (T-192, T-935, T-1066). Do not write a second copy:
`scripts/check-private-replace.py` (CI) refuses each `fs::rename` of
product code outside it and its listed exceptions.

```rust
use pod_core::files::{Mode, Replace, replace};
replace(path, body, Mode::Private)?;
Replace::new(Mode::Keep).follow_link(true).make_dir(true).write(path, body)?;
// A check of the temporary file before the rename (T-1109).
Replace::new(Mode::Private).write_checked(path, body, |tmp| same_key(tmp))?;
```

* The temporary file is in the directory of the target, with a name of
  its own (`.NAME.PID.N.tmp`). It is opened with `create_new` and
  `O_NOFOLLOW`, and gets its mode before the first byte. A file or a link
  at that name is never followed and never removed.
* The file is synced (`sync_all`), renamed over the target, and the
  directory is synced on Unix. On Windows the rename has POSIX semantics
  and writes through, with a bounded retry while another handle holds the
  name (call C829).
* `Mode::Private` gives 0600. `Mode::Keep` gives the permission bits of
  the old file (with no setuid, setgid or sticky bit), and 0600 when there
  is none; on Windows a private file, or, when the old file is open to other
  users, a file that those may read who could read the old one and that nobody
  else may change. `Mode::Exact(bits)` gives the bits.
* With no option, a symbolic link at the path is replaced, not followed.
  `follow_link(true)` follows the links (40 at most) and replaces the
  target, so the link stays; a dangling link gives its target a new file.
* `make_dir(true)` makes each missing directory with mode 0700 (on Windows,
  an access list of the user, SYSTEM and the Administrators alone) and syncs
  its entry.
* `write_checked(path, body, check)` gives `check` the path of the
  temporary file after its write, its sync and its close, before the
  rename. An error of `check` removes the temporary file and leaves the
  target as it was; the error is of the step `Step::Check`, with the kind
  and the text of the error of `check`.
* `in_place_fallback(true)` writes the file in place when the rename
  fails (a bind-mounted file); the result is `Commit::InPlace`.
* `Ok(Commit::Durable)`: the file and its entry are on disk.
  `Ok(Commit::InstalledUnconfirmed(e))`: the file is in place, and a sync
  of a directory failed. `Err`: the old file stays, and no temporary file
  stays.
* The error is an `io::Error` of the kind of its cause. Its text names the
  step and the path: "replace PATH: STEP: CAUSE". `Failed::of(&e)` gives
  the `Step` and the path.
* `replace_private(path, body, bits, in_place_fallback)` is
  `Replace::new(Mode::Exact(bits))` with the error of the system as it
  came, for the callers that add their own text.

The copies of the consumers, with the call that replaces each:

| Consumer | Copy | Call |
| --- | --- | --- |
| podnet | `PodUtils/podnet:crates/podnet-netns/src/report.rs` `write_atomic` (`--report FILE`) | `replace(path, text.as_bytes(), Mode::Private)` |
| podnet | `PodUtils/podnet:src/warp/ssh_config.rs` `save` (`warp ssh-config`) | `Replace::new(Mode::Keep).follow_link(true).make_dir(true).write(path, text.as_bytes())` |
| podssh | `PodUtils/podssh:crates/podssh-cli/src/keygen_cert.rs` `replace` (a certificate) | `replace(path, bytes, Mode::Keep)` |
| podssh | `PodUtils/podssh:crates/podssh-ssh/src/known_hosts/edit.rs` (the new `known_hosts` under its lock) | `replace(path, text, Mode::Keep)` |
| podssh | `PodUtils/podssh:crates/podssh-cli/src/keygen_change.rs` `replace` (a private key, read back and compared before the rename) | `Replace::new(Mode::Private).write_checked(path, text.as_bytes(), CHECK)`, with `same_key` in `CHECK` |
| podvm | `PodUtils/podvm:crates/podvm/src/run/report.rs` `write`, `PodUtils/podvm:crates/podvm-supervise/src/report.rs` (a report); `PodUtils/podvm:crates/podvm/src/initns/hold.rs` `write`, `PodUtils/podvm:crates/podvm-windows/src/machines.rs` `write`, `PodUtils/podvm:crates/podvm-image/src/probe_cache.rs` `write`, `PodUtils/podvm:crates/podvm-complete/src/reach.rs` (a state or a cache file) | `replace(path, body, Mode::Exact(0o644))`: the mode that `std::fs::write` gives now with the umask 022 |
| podvm | `PodUtils/podvm:crates/podvm/src/windows/pull.rs` `write_new` (a base, with its directory) | `Replace::new(Mode::Exact(0o644)).make_dir(true).write(path, bytes)` |
| podrunner | `PodUtils/podrunner:crates/podrunner-slots/src/journal.rs` `compact` (its file has the mode of `File::create`) | `replace(path, lines, Mode::Exact(0o644))`, which also syncs the state directory |
| podrunner | `PodUtils/podrunner:crates/podrunner-remote/src/ledger.rs` (then opened to append); `PodUtils/podrunner:crates/podrunner-slots/src/spool.rs` `spool` (a spooled report) | `replace(path, body, Mode::Private)` |

Not a copy: a rename that gives the new file to another user (`PodUtils/podssh:crates/podssh-cli/src/node_install/system_install.rs`),
streams a large file (the `cp`, `zmodem` and `chat` of podssh;
`PodUtils/podvm:crates/podvm/src/machine/guest.rs` and the kernels of
podvm), moves a directory, or keeps a binary
(`PodUtils/podnet:src/update.rs`).

## Exit codes and the log line

Each class of a `Failure` has one exit code, `Class::exit_code()`, on the
codes of sysexits(3). A tool of PodUtils that ends on a failure exits with
the code of its class, and names the class in its JSON. A test of this
crate holds this table to the code.

| Class | Code | When |
| --- | --- | --- |
| `usage` | 64 | a value that the caller gave cannot be used |
| `notfound` | 66 | a path or a name does not exist |
| `unavailable` | 69 | a service or a path is not available |
| `tempfail` | 75 | a service refused for now; a later try can work |
| `timeout` | 75 | a wait ended at its time limit; a later try can work |
| `protocol` | 76 | the far end broke the protocol |
| `refused` | 77 | the far end refused the credentials or the identity |
| `config` | 78 | a configuration cannot be used; do not restart |
| `revoked` | 78 | a credential that worked is gone; do not restart |
| `policy` | 79 | a local policy refused the action |
| `unsupported` | 80 | the host, the build or the far end does not support the action |
| `permission` | 71 | a file or a directory has the wrong permissions or the wrong owner |
| `suite` | 78 | the far end and this end have no protocol or suite in common |
| `cantcreate` | 73 | an output (a file or a directory) cannot be made or written |
| `internal` | 70 | a fault inside the tool, or a session that ended before its end with no known fault of the far end |
| `data` | 65 | an input was there and its content is wrong: a received file that fails its check, a state file that cannot be read |
| `ioerr` | 74 | a write of an output that is open already failed: the answer of a command to stdout, on a full disk or a device that refuses it |

A unit of a supervisor stops a restart loop with
`RestartPreventExitStatus=64 78 79 80`. The codes 65, 70, 73 and 74 are
not in the list: a later try can work with a correct input, after a freed
disk or after a one-time fault.

One JSON log line of a tool has the keys of `schemas/log.v1.schema.json`:
`schema` (the constant `LOG_SCHEMA`, 1, the first key), `time` (RFC 3339, UTC), `level` (`LOG_LEVELS`: `error`, `warn`, `info`, `debug`, `trace`),
`event` (a dotted name, `relay.session.open`), `fields` (an object), and,
for a failure, `stage` and `class` (the names of `Stage` and `Class`). The
schema comes from the audit line of `pod-broker`; the log of `podportal`
(`pod-portal`) has the same form.

## Codes that a consumer keeps

A consumer can move to the table above at any time. A consumer that keeps
its own code for a fault lists the row here, so that a supervisor and a
script find each difference in one place. Each row names the class that is
nearest to the fault by its meaning. A test of this crate holds each row:
the class exists, the column "Code of the class" is the code of that class,
and the kept code is another one.

| Consumer | Fault | Code | Class | Code of the class | Effect on a supervisor |
| --- | --- | --- | --- | --- | --- |
| podssh | `Revoked`: the operator stopped the reverse relay | 69 | `revoked` | 78 | With `RestartPreventExitStatus=64 78 79 80`, the unit restarts podssh on 69 and stops a tool that gives 78 |
| podssh | `Capability`: the host lacks what a mode needs | 78 | `unsupported` | 80 | With `RestartPreventExitStatus=64 78 79 80`, the unit stops on both codes; with 80 alone, the unit restarts podssh on 78 |
| podvm | A write to stdout that failed (`PodUtils/podvm:crates/podvm/src/names/stdout.rs`): the runtime error of podman's codes | 125 | `ioerr` | 74 | No list of `RestartPreventExitStatus` holds 74 or 125: the unit restarts on both |

## Adoption map

| Consumer | Old path | New path |
| --- | --- | --- |
| podssh | `podssh_ws::text` | `pod_core::text` |
| podssh | `podssh_ws::clock` | `pod_core::clock` |
| podssh | `podssh_ws::names` | `pod_core::names` |
| podssh | `podssh_relay::open::{backoff, CONNECT_TIMEOUT, BACKOFF_FIRST, BACKOFF_MAX}` | `pod_core::backoff::*` |
| podssh | `podssh_relay::cache::*` (the generic part; the token cache goes to `pod-relay`) | `pod_core::files::*`; each function of the process's environment takes an `App` and a lookup `var` |
| podssh | `podssh_relay::session::{Entropy, OsEntropy, NoRandom}` | `pod_core::entropy::*` |
| podnet | `podnet::edge_h2::Metered` | `pod_core::Metered` |
| podnet | `podnet::warp::register::utc_minutes` | `pod_core::clock::utc_minutes` |
| podnet | `podnet::hop::Hop` | `pod_core::Stage` (`Hop::EdgeRegister` is `Stage::EdgeRegister`, and so on); podnet keeps its hints and maps a `Failure` to its `AtHop` |
| podnet | `podnet::exit::Fault` | `pod_core::Class`; podnet keeps its exit codes and maps each class to one |
| podnet | `podnet::decisions::count` | `pod_core::Observer::decision`; podnet's observer keeps the counters |

## Sources

`SOURCES` lists the imported files: podssh `crates/podssh-ws/src/text.rs`,
`clock.rs`, `names.rs`; `crates/podssh-relay/src/cache.rs` and `cache/`; the
entropy of `crates/podssh-relay/src/session/secret.rs`; the `backoff` of
`crates/podssh-relay/src/open.rs`;
the `Metered` of podnet `src/edge_h2.rs`; the `utc_minutes` of podnet
`src/warp/register.rs`.
