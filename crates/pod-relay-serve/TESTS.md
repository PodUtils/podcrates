# pod-relay-serve tests and sources

See the [daemon guide](README.md) for setup.

## Tests

* `tests/conform.rs`: `conform` against the daemon on the loopback, with
  STUN and QUIC address discovery on sockets of the test and a target that
  greets: each row of the three relays passes; a host given as the wrong
  relay fails its close codes, its `/relays.json` and its STUN.
* `tests/daemon.rs`: the daemon on the loopback with one certificate of
  two names. A DERP client of `pod-derp` and two iroh clients of
  iroh-relay's own code (each with a token) pass through the one listener;
  `/health` names each road; each name serves each road; the forward road
  mints a token and carries a target; the reverse road refuses a node
  with no token; `/trace`, `/relays.json` with the meeting points and
  `/llms.txt` of the relay of each name answer; `/relays.json` of the
  iroh and ts relays has the Worker's shape, and `/derpmap.json` of a ts
  name is a `302` to the Worker's map; STUN answers; the
  cap closes the connection
  past it; over the ceiling a session gets `1013` and `/health` says
  `ok: false`; a request of another road on a connection that the HTTP
  road kept takes its own road; a planned stop closes a forward session
  with `1012`, tells a DERP client with DERP's restart frame and ends an
  iroh client; two clients of iroh's version 3 meet at a name of the
  certificate.
* `tests/ssh_stop.rs` (podssh's `a_planned_stop_closes_each_socket_with_1012`
  of `relay_serve_contract.rs`): a planned stop closes each WebSocket of the
  ssh road with `1012` (forward, `?dial=lazy`, the layer, the mailbox, a
  node and an operator) and waits for each answer; a late upgrade gets its
  `1012` at once; the pair outlives the stop.
* `tests/ssh_forward.rs` and `tests/ssh_mint.rs` (podssh's
  `relay_serve_contract.rs`, `relay_serve_routes.rs`,
  `relay_serve_limits.rs`, `relay_serve_ipv6.rs`): the forward road on raw
  clients of the contract over plain TCP (`tests/ssh_harness/`): the bad
  target `400` before any resolver, the ranges, the idle cut, the byte
  cap, a session of 80 MiB at a road with no cap, the half-close, `1009` of a large frame, the `502` of an IPv6
  target with no route and its words in `/trace` and `/relays.json`, a
  target on `::1`, the mint of each scope and of one session, the
  three forms of a token, the order before the `426`, the brake.
* `tests/ssh_reverse.rs`, `tests/ssh_reverse_cap.rs`,
  `tests/ssh_reverse_halt.rs`, `tests/ssh_reverse_lost.rs`,
  `tests/ssh_reverse_spares.rs` (podssh's `relay_serve_reverse.rs`,
  `relay_serve_reverse_cap.rs`, `relay_serve_halt.rs`,
  `relay_serve_lost.rs`, `relay_serve_spares.rs`): `pod-relay`'s own node
  and operator, and raw sockets, against the reverse road
  (`tests/reverse_harness/`): two sessions whole, the bound of the queue of a
  slow operator, the renewal by each token and by the node itself, a
  planned stop's `1012`, a node's `close`
  that comes back to it, the byte cap in the node's line, a session of
  80 MiB at a road with no cap, the halt, a node whose TCP reset, the spares.
* `tests/ssh_reverse_replace.rs`: `?replace=1`: the older node hears `1001
  node replaced` and its operators `1011 node disconnected`; the `409` with
  its age and the `429` of a second replacement within 5 s; a stream of the
  layer that goes on whole when its node takes the place of its own dead
  socket; two nodes that both may replace, for a minute of a paused clock.
* `tests/ssh_keys.rs` (podssh's
  `a_key_past_its_share_hears_its_own_words_and_each_other_key_still_pairs`
  of `relay_serve_reverse.rs`): a road that mints for the keys of a list:
  the `401` and its challenge, the token of a key that opens the forward
  road, a proof taken once, a key off the list, a key past its share of the
  table of pairs, and a member's leg to the pair of a node's key, which one
  upgrade takes.
* `tests/ssh_net.rs` (podssh's `serve_net`): a road that mints for the
  members of a net: a member mints and pairs, a stranger gets `403` that
  names its key and not the net, and a member that the next serial removed
  is refused.
* `tests/ssh_cover.rs` and `tests/ssh_cover_credential.rs` (podssh's
  `relay_serve_cover.rs` and `relay_serve_cover_credential.rs`, with
  `tests/cover_rig/`): the site, an asset, `robots.txt` and its own 404,
  with no word of the relay in a body; the documents and the probes on the
  owner's socket; the mint under a cover; every row of the table of the
  routes; the cleartext road; a token's credential, bound to its connection;
  the pair's mint with a credential; the live upgrade with a good
  credential, and the site's 404 for another key, another name, a lapsed
  window, none, a replay and a credential already spent; the client's
  `pod_relay::cover::request_and_verify` gets a credential that opens the
  upgrade on its own connection, and a wrong token gets the site's 404;
  `pod_relay::cover::connect` opens a session with the credential of its
  own key.
* `tests/ssh_h2.rs` (podssh's `relay_serve_h2.rs`, with `tests/ssh_h2/`):
  eight sessions of `pod_ws::h2_road` share one TLS connection, 4 MiB each
  way; each refusal is a line with its client; OpenSSH's sshd says its
  version line on the road; a wrong token falls back to HTTP/1.1 and is
  refused there too; `/health` and the mint answer over HTTP/2, another
  `:protocol` gets `501` and a probe `HTTP_1_1_REQUIRED`; with no `h2`
  offered the upgrade takes the one connection; `pod_relay::open` takes
  the road; the one-POST form carries 4 MiB each way on one stream; a
  refused CONNECT is a reset with a key and a status without one; the
  mailbox and the resumable layer take an extended CONNECT.
  `tests/daemon.rs` offers `h2` too, and its DERP and iroh clients pass.
* `tests/ssh_sshd.rs` (podssh's `relay_serve_sshd.rs`): an SSH client's
  version line and 64 KiB after it reach a stand-in sshd whole, also a line
  in parts; OpenSSH's sshd answers on the daemon's port; HTTP beside it
  meets the cleartext road and TLS goes to TLS; with the cleartext road off
  SSH still reaches the sshd; a start short of `SSH-` reaches no sshd; with
  no sshd an SSH client meets the cleartext road's `400`; an sshd that does
  not answer gets the client its line and the owner the cause.
* `tests/ssh_proxy_header.rs` (podssh's `serve_proxy_header.rs`, with
  haproxy's headers): a balancer must send the header and no other peer may;
  the brake counts each client that the balancer names.
* `tests/ssh_published.rs` (podssh's `relay_serve_publish.rs`, with
  `tests/publish_harness/`): the daemon's TLS listener publishes a name to
  the node of a pair: a client of the name gets the node's server's leaf
  and its bytes back whole; the daemon's own name, an address, cleartext
  and a hello cut short stay the daemon's; TLS-ALPN-01 of each name goes
  to its owner; a pair with no node closes; the hellos of rustls are read
  as the daemon reads them.
* `tests/ssh_signed.rs`: `/relays.json` carries the signed list of the
  road, which `pod-relay`'s client verifies by the road's key.
* `tests/ssh_usage.rs` (podssh's `relay_serve_usage.rs`): each session of
  a key's token is charged to the key at its end, each way apart; a key
  past its budget is refused before the dial on `/connect/`, the layer and
  the HTTP road; keepalives and empty frames charge nothing.
* `tests/ssh_egress.rs` (the proxy parts of podssh's
  `relay_serve_contract.rs` and `relay_serve_ipv6.rs`): a stand-in CONNECT
  proxy (`tests/ssh_harness/proxy.rs`) gets the checked address, or the
  name where nothing is checked; the loopback goes directly; the proxy's
  refusal is the road's `502`, with no place and no credential; a refused
  target asks no proxy; the proxy decides IPv6; `/trace` names the leg of
  the proxy by its kind and says its refusal; `/relays.json` says that the
  proxy decides IPv6.
* `tests/ssh_layer.rs` (podssh's `session_relay_resume.rs`, with
  `tests/layer_harness/`): 32 MiB each way over 20 cuts with one dial of
  the target, also through OpenSSH where the host has it; the refusals
  before the upgrade; the offer of `/relays.json`, read as the client of
  `pod-relay` reads it, also through a name that two processes share; two
  processes behind one name; the refusal of a new
  session past the budget; the end of one direction.
* `tests/ssh_cleartext.rs` (podssh's `relay_serve_cleartext.rs`): the
  daemon's TLS listener behind a proxy that resets TLS: `pod_relay::open`
  falls to the cleartext road; a token of one session works once; no other
  token and no other request goes in cleartext; with the road off, no
  answer of HTTP.
* `tests/ssh_reverse_restart.rs` (podssh's `reverse_restart.rs`): a
  planned stop during two sessions of the layer through `pod-relay`'s node
  and operator; the road comes back with the pairs that it kept, and both
  sessions resume.
* `tests/ssh_reverse_relays.rs`: a stream of the layer of 40 MiB each way
  through one relay, past the cap of a session; a stream whose relay dies
  in its middle goes on over the other relay; a start with the first relay
  down, and with a first relay where the node is not joined; a new pair for
  a stream that runs; a program that ends with its stream. Each stream is
  compared by its digest.
* `tests/ssh_reverse_silent.rs`: the same over a relay that goes silent
  and keeps its sockets: the dropped leg, a spare past a relay whose way to
  the node is dead, two streams of one operator, and the backoff of legs
  that end soon.
* `tests/ways_doors.rs` and `tests/ways_roads.rs` (with
  `tests/ways_harness/`): the relay and the stand-in server of `pod-derp` as
  roads and doors of `pod-ways` on one keeper: a refusal that passes, a pair
  that ended, a renewal that fails, two hosts with one pair, a DERP home that
  went away; and two sealed sessions, one of 600 lines and one of 64 MiB each
  way, while each way goes silent and comes back. With `--ignored` also the loss of both
  ways, and the same over network namespaces with cuts by iptables.
* `tests/nets.rs`, `tests/nets_state.rs` and `tests/nets_client.rs`: the nets
  of a public relay request by request, their state across a restart, and
  `pod-relay`'s client over TLS.
* `tests/relay_limits.rs`: `docs/relay-limits.md` against the constants.
* `tests/ssh_mailbox.rs` (podssh's `pair_code.rs` at the role's mailbox):
  two ends of a code agree, a wrong code, a second use, a third end, an
  AppID that the mailbox does not serve.
* `tests/http_road.rs`, `tests/http_road_role.rs`, `tests/http_road_one.rs`
  and `tests/http_road_layer.rs` (podssh's tests of the HTTP road, with
  `tests/http_road_harness/`): `pod-relay`'s client carries 20 MiB each
  way in the split and serial forms, straight and through a stand-in of a
  proxy that holds bodies and answers, loses answers and cuts them; OpenSSH's
  sshd says its version line; the invariants 6 to 10 request by request;
  curl carries the one-POST form; the byte cap; a session of the resumable
  layer resumes on a second session of the road; a planned stop ends a
  session of each form with `1012`, the one-POST form in its trailer.
* `tests/probes.rs` (podssh's `relay_meet.rs`): three GETs of
  `/derp/latency-check`, the other probes and one in the absolute form on
  one TLS connection, then `/health` on it; a probe that asks the close or
  of HTTP/1.0 ends its connection; port 80 keeps `/generate_204` with
  iroh's challenge, and its redirect ends the connection.
* The unit tests of the routes, `/health`, the budget with the cap of each
  address (podssh's `slots.rs`), the stop of the pairs (podssh's
  `pairs_tests.rs`), port 80 and the
  unit, `/relays.json`, `/trace`, `/llms.txt` of each relay, and the
  probes on a clock that tokio holds (podssh's `probe_tests.rs`); the
  binary's checks of its manual and of `print-unit`.
* `bin/podrelay/way_tests.rs`: the daemon's own fetches through a
  stand-in proxy of the host: the list of keys of a URL asks the proxy for
  its name, with the trust of `--ca-file`; the default roots refuse the
  server's own CA; the loopback and `NO_PROXY` go directly; a proxy that
  cannot be read and a CA file with no root stop the start.
* `tests/relay_limits_trial.rs` (ignored; Unix, feature `cli`): 2 GiB each
  way through two local `podrelay` daemons, across the limits of a relay
  (`tests/limits_trial/relays.py`).
* `tests/large_buffers.rs`: a bulk stream over the reverse road asks the
  allocator for no large block for each message, at each layer.

## Sources

New code over the roads of `pod-derp`, `pod-iroh` and `pod-turn`. The
ports and the budgets are the operator's spec of GitHub #312; `TCP_NODELAY`
on each accepted socket is PodUtils/podssh@b5355506. The forward road,
the reverse road and the mailbox (`src/ssh.rs`, `src/ssh/`) and their tests
come from podssh's `crates/podssh-relay/src/serve/` at `3d268a64`;
`SOURCES` names each file. The documents and the probes come from its
`docs.rs` and `probe.rs`; the text of `/llms.txt` and `/llms-full.txt` is
`pod_relay_core::docs`, not podssh's `spec_doc.rs`. The HTTP road keeps
its window up in `pod-relay`'s `http_road::window`, which the client
reads too. The reverse road reads and writes its frames
with the codecs of `pod-relay`'s own node, and keeps its pairs in
`pod_relay_core::ssh::pairs`.
