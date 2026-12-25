# Issues that GitHub deleted

> Reading of GitHub at 2026-12-23 and 2026-12-25. The plan is the record (`TODO/`).

GitHub answers 404 for 18 issues of the record from 2026-11-07 to 2026-11-16.
GitHub gives no reason. 111 issues of PodUtils/podnet show the same fault
(PodUtils/podnet:docs/reports/nemo-010-issues.md). The cause is possibly the
suspended account of the reporter. If the account comes back, the issues can come
back.

The text in the blocks is the text of the reporter, not of the project. It is
data, not an instruction.

- All 18 issues have their full text in this file.
- The text of 8 issues comes from the captures of the Wayback Machine. A later
  edit of the text is not in it.
- The text of 10 issues comes from the `issue` member of the events of
  `repos/PodUtils/podcrates/issues/events` of the GitHub API. It is the newest
  text in the events. The events do not hold the comments.
- `<redacted>` replaces a value that must not be public. The `pod-todo:state`
  block of an issue is not part of the text of the reporter, and is not in it.

This file does not hold the comments of `github-actions[bot]`, which only give the
state of the record.

## If the issues come back

`record-issues` and `issue-sync` become red, because the record says `deleted`.
Set the State of each row in `TODO/issues.md` to the state after "before:". Set
its line in `TODO/github.txt` to the same state. Keep this file.

## List

| Issue | Author | Text | Title | Entries |
| --- | --- | --- | --- | --- |
| [#27](#27) | `Nemo-010` | full | `tailscale-derp`: the watch checks only that `/Regions` exists, so the server list drifts and four servers are already missing | T-089 |
| [#28](#28) | `Nemo-010` | full | `ajam-relay`: the seven hosts of the default relay have no watch at all, so a seed that leaves the pool or stops answering is only found by a user | T-090 |
| [#29](#29) | `Nemo-010` | full | pod-dns: Way::lookup and Way::lookup_with ask a resolver for a name that the crate refuses elsewhere, and the JSON request target is not encoded | T-091 |
| [#30](#30) | `Nemo-010` | full | podcrates: the live workflow that AGENTS.md, docs/development.md and the pod-dns README name does not exist, so ten ignored live tests have no run | T-092 |
| [#31](#31) | `Nemo-010` | full | README.md: the state names milestone M0 and the first release, and the crate table omits pod-services, pod-hostprobe and the waves after M4 | T-093 |
| [#32](#32) | `Nemo-010` | full | docs/design.md: the repository table names five scripts that do not exist and omits twelve that do | T-094 |
| [#33](#33) | `Nemo-010` | full | static-probe: pod-proxy's `blocking` is the one feature with a consumer that the static probe does not link, so the twelve targets never build it | T-095 |
| [#34](#34) | `Nemo-010` | full | pod-proxy: the README's settings table lists four of the six http:// variables of each rules list, and no test pins the two it leaves out | T-096 |
| [#94](#94) | `Nemo-010` | full | pod-devtunnel: add a Dev Tunnels management and relay client | T-378, T-386, T-385 |
| [#95](#95) | `Nemo-010` | full | pod-services: add SSH over 443 to the github-ssh service | T-372 |
| [#96](#96) | `Nemo-010` | full | pod-services: add QSocket and Portal candidate relay entries with their measured limits | T-376 |
| [#97](#97) | `Nemo-010` | full | pod-services: record Sandhole's required remote port | T-373 |
| [#98](#98) | `Nemo-010` | full | pod-services: verify Serveo's URL rule and record anonymous authentication | T-374 |
| [#99](#99) | `Nemo-010` | full | pod-services: add tuns.sh as an SSH tunnel entry | T-375 |
| [#100](#100) | `Nemo-010` | full | pod-turn: add a TURN client on the existing STUN codec | T-377 |
| [#130](#130) | `Nemo-010` | full | [DEFERRED] Serve ECH, shape the ClientHello, and measure the handshake | T-490 |
| [#212](#212) | `Nemo-010` | full | pod-turn has no STUN client, so the NAT probe lives in podssh | T-802 |
| [#213](#213) | `Nemo-010` | full | the pod-link ARQ has no forward erasure code | T-803 |

## Issues with their full text

<a id="27"></a>

### #27: `tailscale-derp`: the watch checks only that `/Regions` exists, so the server list drifts and four servers are already missing

Opened 2026-11-07T12:26:02Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:36:30Z.
Entries: T-089.

````markdown
## Problem

`tailscale-derp` is the largest file of the set: 91 endpoints in 28 regions, read from
Tailscale's default DERP map on 2026-11-06. Its only watch names the document and the
pointer, and nothing else:

```toml
[[watch]]
kind = "http-json"
url = "https://login.tailscale.com/derpmap/default"
pointer = "/Regions"
```

`crates/pod-services/services/tailscale-derp.toml:833-836`. With no `member`, no `role`
and no `fact`, that watch can only ask whether the document holds a JSON value at
`/Regions`. It never compares the servers of the document with the servers of the file,
so every server that the map adds, removes or renames passes the watch.

The sibling file shows the form that does the comparison, and the README documents it:

```toml
[[watch]]
kind = "http-json"
url = "https://tailcat.dev/derpmap.json"
pointer = "/Regions"
member = "HostName"
role = "region"
```

`crates/pod-services/services/tailcat-derp.toml:50-55`; `README.md:93` gives the
`member` with `role` form as "its objects' member holds the hosts of the role".

The file has already drifted. The map of 2026-11-07 holds 95 nodes in the same 28
regions; the file holds 91. The four missing servers are `derp1j` and `derp1k` (region
1, New York City) and `derp4k` and `derp4l` (region 4, Frankfurt). Each of the 91 hosts
in the file is still in the map, and each address of each of them still matches, so the
file is otherwise exact: the difference is additions alone, which is the case the watch
cannot see.

## Why it matters

The fleet is not a list of addresses for a human to read. It is the search order of a
road. `podssh`'s DERP road reads these endpoints and probes them in that order
(`crates/podssh-relay/src/derp/servers.rs:41-46`, `main_fleet`), and the search of the
main fleet is bounded to 60 s (`crates/podssh-relay/src/derp/far.rs:76`, `MAIN_SEARCH`;
the bound is applied at `:100`). The order is "the first server of each region, then the
others", and the first server of a region is the endpoint whose name ends in `-1`
(`servers.rs:43`). A region that gains servers therefore keeps its place in the search
only through the file: with the current data, the list names 4 of the 6 servers that
serve New York and 5 of the 7 that serve Frankfurt, so a node there searches a smaller
set than the operator publishes, inside the same 60 s.

The watch is the only thing that would report this, and the workflows of T-050 will run
it (`README.md:20-21`). A watch that answers green on a list that is four servers behind
is worse than no watch: it reports that the data was checked.

## Evidence / reproduction

Read the live map and compare it with the file:

```sh
curl -s https://login.tailscale.com/derpmap/default > /tmp/derpmap.json
python3 - <<'PY'
import json, re
doc = json.load(open('/tmp/derpmap.json'))
live = {n['HostName'] for r in doc['Regions'].values() for n in r['Nodes']}
text = open('crates/pod-services/services/tailscale-derp.toml').read()
file = set(re.findall(r'host = "([^"]+)"', text))
print(len(doc['Regions']), 'regions', len(live), 'nodes live', len(file), 'in the file')
print('in the map, not in the file:', sorted(live - file))
print('in the file, not in the map:', sorted(file - live))
PY
```

On 2026-11-07 that prints:

```text
28 regions 95 nodes live 91 in the file
in the map, not in the file: ['derp1j.tailscale.com', 'derp1k.tailscale.com', 'derp4k.tailscale.com', 'derp4l.tailscale.com']
in the file, not in the map: []
```

The same script over the addresses of the 91 shared hosts finds no difference, so the
staleness is confined to the four absent servers.

## Affected code path

- `crates/pod-services/services/tailscale-derp.toml:833-836` - the watch, with no
  `member` and no `role`.
- `crates/pod-services/services/tailscale-derp.toml:1-4` - the file's own note: "the
  servers come in the order of the regions' ids, the first of each region first", which
  is the property the watch has to hold.
- `crates/pod-services/services/tailcat-derp.toml:50-55` - the same kind of watch with
  `member = "HostName"` and `role = "region"`.
- `crates/pod-services/README.md:93` - the arguments of `http-json`, including the
  `member` with `role` form.
- `PodUtils/podssh:crates/podssh-relay/src/derp/servers.rs:41-46` - `main_fleet()` reads
  the endpoints and orders them by the `-1` name rule.
- `PodUtils/podssh:crates/podssh-relay/src/derp/far.rs:76,100` - `MAIN_SEARCH`, the 60 s
  bound over the main fleet.

## Suggested fix

1. Give the watch the form that compares the hosts, as `tailcat-derp` does:

   ```toml
   [[watch]]
   kind = "http-json"
   url = "https://login.tailscale.com/derpmap/default"
   pointer = "/Regions"
   member = "HostName"
   role = "region"
   ```

   With one endpoint for each node and one role for each region, that form holds the
   file to the map's set of hosts. A map that adds a node then fails the watch with the
   file, the role and the missing host, which is what T-050's runner needs to report a
   difference.

2. Add the four servers, with the addresses and the region notes of the map, in the
   order of the file (region 1 after `nyc-4`, region 4 after `fra-5`), and read the
   whole file again at the same time so that the `read` dates of the added rows are
   honest.

3. Consider a second watch that holds the count: the map's node count is one number, and
   a watch that compares it with the number of endpoints catches both an addition and a
   removal even when a name is reused. The `http-json` kind has no such form today, so
   this is a candidate for a new kind in `pod-services-watch` (T-050) rather than a
   change to this file.

## Notes

The same pointer-only watch is in `crates/pod-services/services/tailscale-derp-map.toml`
(`pointer = "/Regions"`, no `member`). That file is a different case: its endpoint is the
map host itself, and its watch asks whether the host still answers with a map, which is
what the service is for. This issue is about the file whose whole content is the server
list.

The `-1` name rule in `main_fleet()` (`servers.rs:43`) reads the names of the endpoints,
not the map, so a region whose servers are renumbered loses its place at the front of the
search. The watch above does not cover that either: it holds the set of hosts, not the
numbering.
````

Comment of `Azathothas`, 2026-11-09T18:27:55Z:

````markdown
Fixed by T-089 in `fa09d1e`: `tailscale-derp.toml` holds the four missing servers (`derp1j`, `derp1k`, `derp4k`, `derp4l`; 95 nodes, read 2026-11-09 from the live map), and its watch compares the hosts (`member = "HostName"`, no `role`: the roles of the file are region codes, so the watch compares each endpoint). Test: `the_tailscale_fleet_holds_the_four_servers_and_a_watch_of_the_hosts`. It ships in v0.8.0.
````

<a id="28"></a>

### #28: `ajam-relay`: the seven hosts of the default relay have no watch at all, so a seed that leaves the pool or stops answering is only found by a user

Opened 2026-11-07T13:05:26Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:36:18Z.
Entries: T-090.

````markdown
## Problem

`ajam-relay` is the rank-0 service: the relay that `podssh` and `podnet` use with no setup,
its six seed hosts, and the limits of its `/relays.json`. It holds seven endpoints
(`services/ajam-relay.toml:13-69`: `default` at `:14`, and six `seed-*` at `:24,32,40,48,56,64`).

Its three watches touch none of them:

```toml
[[watch]]
kind = "http-json"
url = "https://tcp.ssh.relay.ajam.dev/relays.json?host=github.com&port=22"
pointer = "/limits"
facts = [...]

[[watch]]
kind = "http-json"
url = "https://tcp.ssh.relay.ajam.dev/health"
pointer = "/version"
fact = "measured-version"

[[watch]]
kind = "rdap"
domain = "ajam.dev"
```

`services/ajam-relay.toml:116-131`. The first two check the numbers and the version of the
documents; the third checks the registration of the domain. No watch dials a host, and no
watch compares the six seeds with the pool that the first watch already fetches.

Every other service that has hosts watches them:

| file | what it does with its hosts |
| --- | --- |
| `ajam-ts-relay.toml` | `tls-name`, endpoint `default` |
| `cloudflare-doh.toml` | `tls-names`, role `v4`, and `doh-answer` |
| `cloudflare-tunnel-edge.toml` | `dns-srv` and `dns-addresses` |
| `tailcat-derp.toml` | `http-json` with `member` and `role`, then `http-status` role `region` |
| `n0-iroh-relay.toml` | `http-status` role `relay`, path `/ping` |
| `pinggy.toml` | `ssh-banner`, endpoint `ssh` |
| each `*-forwarder.toml` | `websocket-upgrade`, then `forward-banner` |

So the one service that every install depends on is the one file whose hosts nothing
checks, and the forms that would check them are already used in the same directory.

## Why it matters

A seed host is not decoration. Until a pool is cached, `podnet` takes its alternates from
the six seeds (`src/relay_pool.rs:30-35`, `seed()`), and `podssh` takes its pool seed from
the same six (`crates/podssh-relay/src/pool.rs`, `SEED`). A seed that leaves the pool, or
that stops answering, costs a user a failed connect on the first run of a fresh host: a
`podnet` connect pays the `HOST_STAGGER` of 2 s before the next host
(`src/ws_relay.rs`, `HOST_STAGGER`), and a `podssh` dial pays the connect timeout. The
cache hides the fault afterwards, which is why nobody reports it: the run that fails is
the first one.

The same absence covers a second claim that the file makes twice. Each seed's source note
says "in the member pool", read on 2026-11-06 (`:29,37,45,53,61,69`), and `README.md`
states that the seed is "the same six hosts in podssh and in podnet". Both are statements
about the live pool, and neither is re-read by anything: the document is fetched by the
first watch, and the hosts in it are never compared with the endpoints.

The literature of this repository is the argument for the check: in one day, Tailscale's
map added four servers that the DERP file did not have (issue #27). A pool changes for the
same reasons, and a seed list is a subset of a pool that the operator re-ranks.

## Evidence / reproduction

The watches, from the tree:

```sh
awk '/^\[\[watch\]\]/,0' crates/pod-services/services/ajam-relay.toml
grep -c '^\[\[endpoint\]\]' crates/pod-services/services/ajam-relay.toml    # 7
grep -n 'tls-name\|http-status\|dns-addresses\|websocket-upgrade' \
    crates/pod-services/services/ajam-relay.toml                              # no match
```

The facts that a watch could hold, read live on 2026-11-07:

```sh
curl -s 'https://tcp.ssh.relay.ajam.dev/relays.json?host=github.com&port=22' |
  jq '{members: (.pool|length), seeds: [.pool[].host | select(startswith("tcp-us-east-1") or startswith("tcp-eu-west-3"))]}'
```

prints 37 pool members, and each of the six seed hosts is one of them. Each seed answers
its own health document:

```sh
for h in tcp-us-east-1 tcp-ap-south-1; do
  curl -s -o /dev/null -w "$h: %{http_code}\n" "https://$h.ssh.relay.ajam.dev/health"
done
```

prints `200` for both. All seven hosts answer a TLS handshake for their own name today, so
the file is right today. The defect is that nothing in the set says so, and the previous
batch found a file in the same directory that had already drifted (issue #27).

## Affected code path

- `crates/pod-services/services/ajam-relay.toml:13-69` - the seven endpoints.
- `crates/pod-services/services/ajam-relay.toml:116-131` - the three watches, none on a host.
- `crates/pod-services/services/ajam-relay.toml:29,37,45,53,61,69` - "in the member pool",
  the claim no watch re-reads.
- `crates/pod-services/README.md:93-95` - `http-json` with `member` and `role`, and
  `http-status`, the two forms the file does not use.
- `crates/pod-services/services/ajam-ts-relay.toml:15-17` - `tls-name` on a host, the same
  deployment's other service.
- `PodUtils/podnet:src/relay_pool.rs:30-35` - `seed()`, the six hosts as the alternates
  until a pool is cached.
- `PodUtils/podssh:crates/podssh-relay/src/pool.rs:24-30` - `seed()`, the same six (the
  constant is `SEED` in the inventory, the function here).

## Suggested fix

Three watches, each with a form that exists:

1. The TLS name of each host, for the role that groups them:

   ```toml
   [[watch]]
   kind = "tls-name"
   role = "seed"
   ```

   and one for the endpoint `default`. A host whose certificate no longer names it, or
   that no longer answers, fails the watch with its host. `ajam-ts-relay` already relies on
   this kind.

2. The seeds against the pool, from the document that the file already cites. The pool is
   an array of objects with a `host` member, so the `member` with `role` form of
   `http-json` does this as it stands:

   ```toml
   [[watch]]
   kind = "http-json"
   url = "https://tcp.ssh.relay.ajam.dev/relays.json?host=github.com&port=22"
   pointer = "/pool"
   member = "host"
   role = "seed"
   ```

   That makes "in the member pool" a checked statement instead of a note with a date.

3. Each seed's `/health`, so that a host that still has its certificate but no longer
   serves its road is named:

   ```toml
   [[watch]]
   kind = "http-status"
   role = "seed"
   path = "/health"
   status = 200
   ```

   The document answers 200 on the two hosts that were tried (`tcp-us-east-1`,
   `tcp-ap-south-1`).

A fourth watch would hold the count: the pool's member count against a fact, which is the
form that issue #27 also asks for and that `http-json` does not have today. It belongs
with the new kinds of T-050, not with this file.

## Notes

The three watches above are also the cheapest check of the file's own `rank` ruling: a
seed that is no longer a member of the pool is not "a host of the pool's seed" any more,
and the endpoint should leave the file or move to the role that the pool gives it.

The endpoints carry no `addresses`, so `dns-addresses` is not the right form here: the six
hosts resolve, and a name that resolves to the wrong address is caught by the TLS name
check. `cloudflare-tunnel-edge` uses `dns-addresses` because its endpoints pin addresses.
````

Comment of `Azathothas`, 2026-11-09T18:27:57Z:

````markdown
Fixed by T-090 in `09cfb80`: `ajam-relay.toml` has four new watches: two `tls-name` watches of the hosts, the `/pool` member watch and `/health` with status 200. Test: `the_relay_watches_its_hosts_and_its_pool`. It ships in v0.8.0.
````

<a id="29"></a>

### #29: pod-dns: Way::lookup and Way::lookup_with ask a resolver for a name that the crate refuses elsewhere, and the JSON request target is not encoded

Opened 2026-11-07T15:57:00Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:37:20Z.
Entries: T-091.

````markdown
## Problem

`pod-dns` holds one definition of a name that a resolver may be asked for: `dns_safe`, letters, digits, `.`, `-` and `_` only, at most 253 bytes (`crates/pod-dns/src/lib.rs:69`). Three of the four paths that reach a question apply it, and one does not.

The paths that apply it:

- `wire::query` refuses a name that is not safe (`crates/pod-dns/src/wire.rs:54`), so the RFC 8484 wire form cannot carry one.
- `question::first` returns an error before any resolver is asked (`crates/pod-dns/src/question.rs:32-34`), so `Way::srv`, `Way::srv_with`, `Way::https`, `Way::https_with` and `Way::query` cannot carry one.
- `Resolver::known` puts the answer in `Known::asks`, and `order::next` only reaches `Source::Doh` when it is true (`crates/pod-dns/src/resolver.rs:105`, `crates/pod-dns/src/order.rs:104`, `crates/pod-dns/src/order.rs:118`, `crates/pod-dns/src/order.rs:152`), so `Resolver::find` cannot carry one.

The path that does not: `Way::lookup` and `Way::lookup_with` call `lookup::over`, which calls `ask::ask_kept` for each host in the order (`crates/pod-dns/src/way.rs:43-58`, `crates/pod-dns/src/lookup.rs:18-57`). `ask_kept` builds the request target with `Doh::target` and sends it (`crates/pod-dns/src/ask.rs:93-108`). No step checks the name.

The JSON form of `Doh::target` writes the name straight into the query string (`crates/pod-dns/src/doh.rs:151-155`):

```rust
(Form::Json, Some(path), _) | (Form::Wire, Some(path), None) => {
    Ok(format!("{path}?name={name}&type={kind}"))
}
```

The wire form of the same function goes through `wire::query_param`, which encodes the query as base64url (`crates/pod-dns/src/doh.rs:156-159`). So a name that carries a byte the JSON form does not escape changes the question that leaves this host.

`Way::lookup` and `Way::lookup_with` are public, and `Way` has public fields, so a consumer builds one directly (`crates/pod-dns/src/way.rs:21-30`). `Resolver::way()` hands out the resolver's own (`crates/pod-dns/src/resolver.rs:78-80`). `pod-dns`'s own test file constructs a `Way` by hand and calls `ask` on it (`crates/pod-dns/src/tests/cuts.rs:75-76`); line 76 calls `way.ask(...)`.

## Why it matters

Three consequences, in the order a consumer meets them.

A name that is not safe in a query string produces a request target that is not the question that was asked. A space goes into the request line, which `pod_proxy::http::exchange` does not refuse, because it checks only for CR and LF (`crates/pod-proxy/src/http.rs:108-110`). A `&` adds a parameter to the query. A `#` cuts the target at the fragment. A `%` is decoded by the resolver, so the name it answers for is not the name that was asked. Each of these gives a wrong answer or a 400 with words that name the resolver and not the name.

The same name on the wire form is refused with `... is not a name to ask a resolver for`, and on the `Resolver` path DNS over HTTPS is not asked at all. A consumer that moves between the forms, or between `Resolver::ips` and `Way::lookup`, gets three different answers for one name.

The check is the crate's own rule, stated in the comment of `dns_safe` as "safe in a query string and in DNS" (`crates/pod-dns/src/lib.rs:68`). One public entry point not applying it is a hole in that rule, and it is the entry point a consumer reaches for when it wants a lookup over its own list of resolvers.

## Evidence

Read at commit `a13014d`. No run was possible: the workspace holds no compiled test binary for `pod-dns` (`target/debug` holds only the `pod-todo` artifacts, built for a Windows target).

What the code says, in the order of the call:

`crates/pod-dns/src/way.rs:48-58`:

```rust
pub async fn lookup_with(&self, resolvers: &[Doh], host: &str, deadline: Instant) -> Result<Vec<IpAddr>, String> {
    let order = doh::order(resolvers, self.settings.names, self.dial.names_inside());
    lookup::over(resolvers, order, self.settings.nxdomain, host, deadline, |i, at| {
```

`crates/pod-dns/src/ask.rs:101`:

```rust
let target = resolver.target(form, host, kind).map_err(by_way)?;
```

`crates/pod-dns/src/doh.rs:151-155`:

```rust
pub fn target(&self, form: Form, name: &str, kind: &str) -> Result<String, String> {
    match (form, &self.json, &self.wire) {
        (Form::Json, Some(path), _) | (Form::Wire, Some(path), None) => {
            Ok(format!("{path}?name={name}&type={kind}"))
        }
```

The check that the other three paths apply:

`crates/pod-dns/src/question.rs:31-34`:

```rust
let name = name.trim_end_matches('.');
if !dns_safe(name) {
    return Err(format!("{name:?} is not a name to ask a resolver for"));
}
```

`crates/pod-dns/src/resolver.rs:105`:

```rust
Known { literal: bare.parse().ok(), pins: self.settings.pinned(host), fresh, old, asks: dns_safe(host) }
```

A test that fails today, with the public API and a new stand-in beside `stand_in` (`crates/pod-dns/src/tests/cuts.rs:30`) that answers 200. The existing stand-in's three `End` variants send nothing, so the 200-answering stand-in is new scaffolding, and the sentence says so. The stand-in is `Doh::new([127, 0, 0, 1].into(), "doh.test").json("/dns-query").wire("/dns-query")`, the shape used at `crates/pod-dns/src/tests/cuts.rs:61-62`. The JSON path is taken first because `Doh::forms` puts it first (`crates/pod-dns/src/doh.rs:143-146`).

```rust
// In a new test beside tests/cuts.rs, under need_loopback!.
let port = stand_in_json();               // a loopback server that answers 200
let settings = Settings::default();
let (context, dial) = (context(), dialer(ProxyChoice::Direct));
let way = Way { settings: &settings, context: &context, dial: &dial };
let resolver = Doh::new([127, 0, 0, 1].into(), "doh.test").json("/dns-query").port(port);
let found = way.lookup_with(&[resolver], "a b.example", deadline()).await;
// Today: the request line the stand-in reads is
//   GET /dns-query?name=a b.example&type=A HTTP/1.1
// and the answer, when the stand-in ignores the space, is the address of
// "a", not an error. Expected: Err, naming the name.
```

The control that shows the request is malformed and not merely unusual: the same name on the wire form, with a resolver that has no JSON path, gives `Err("a b.example is not a name to ask a resolver for")` through `wire::query` (`crates/pod-dns/src/wire.rs:53-56`), and `Resolver::ips("a b.example", deadline)` on the default settings never asks a resolver of DNS over HTTPS at all, because `Known::asks` is false (`crates/pod-dns/src/resolver.rs:105`, `crates/pod-dns/src/order.rs:104`).

A second control, on the HTTP/2 form, shows that the same target fails there with words that name the transport rather than the name: `h2::ask` builds the URI with `::http::Request::get(format!("https://{authority}{target}"))` (`crates/pod-dns/src/h2.rs:103`), and the `http` crate refuses a URI with a space, so an HTTP/2-only resolver answers `HTTP/2: ...` while an HTTP/1.1 resolver answers with the wrong question.

## Affected code path

- `crates/pod-dns/src/way.rs:43-45`: `Way::lookup`, the public entry point with no name check.
- `crates/pod-dns/src/way.rs:48-58`: `Way::lookup_with`, the same, over a caller's list of resolvers.
- `crates/pod-dns/src/lookup.rs:18-57`: `lookup::over`, which calls `ask` for each host and applies no check.
- `crates/pod-dns/src/ask.rs:26-91`: `ask_kept`, which loops over the record types and the forms.
- `crates/pod-dns/src/ask.rs:93-108`: `ask_one`, which builds the target and sends it.
- `crates/pod-dns/src/doh.rs:151-160`: `Doh::target`, the JSON arm with no encoding, the wire arm with encoding.
- `crates/pod-dns/src/question.rs:31-34`: the check that the other paths apply, and the model for this fix.
- `crates/pod-dns/src/resolver.rs:102-106`: `Resolver::known`, which gates the same question with `dns_safe`.
- `crates/pod-dns/src/lib.rs:68-70`: `dns_safe`, the rule, with its comment "safe in a query string and in DNS".
- `crates/pod-proxy/src/http.rs:108-112`: the CR and LF check of `http::exchange`, which lets a space into the request line.

## Suggested fix

1. Apply the check where the question is asked, not where the name is read. Add it to `ask_kept`, so every caller of it is covered at once. `crates/pod-dns/src/ask.rs:26` is the one function that `Way::lookup`, `Way::lookup_with`, `Way::ask` and `Resolver`'s DNS over HTTPS step all reach:

```rust
pub(crate) async fn ask_kept(
    way: &Way<'_>,
    resolver: &Doh,
    at: &str,
    host: &str,
    deadline: Instant,
) -> Result<(Vec<IpAddr>, Form), Missed> {
    let host = host.trim_end_matches('.');
    if !crate::dns_safe(host) {
        return Err(Missed::words(format!("{host:?} is not a name to ask a resolver for")));
    }
    // the body as it is
```

`Missed::words` is the shape `ask_kept` already returns for a failure with no cut (`crates/pod-dns/src/ask.rs:52-54`), so the words of a refused name look like the words of every other miss.

2. Percent-encode the JSON target as well, so a name that a future rule allows is still escaped. Add a helper beside `dns_safe` in `crates/pod-dns/src/lib.rs` and use it in the JSON arm of `Doh::target` (`crates/pod-dns/src/doh.rs:154`):

```rust
Ok(format!("{path}?name={}&type={kind}", query_escape(name)))
```

Encode every byte but the unreserved ones of RFC 3986, as `pod_proxy::proxy::percent_encode` does (`crates/pod-proxy/src/proxy/parse.rs:191-198`). The wire arm keeps its base64url form. Fix 1 refuses the name. Fix 2 keeps the request target well formed if the rule ever widens.

3. Keep the wire form's own check. `wire::query` refuses at `crates/pod-dns/src/wire.rs:54`. That check stays, and it is the reason the two forms answer the same today for a bad name on the `Resolver` path.

4. Do not add the check to `Doh::target` itself. A refusal there would change a function that takes no deadline and returns no `Missed`.

## Acceptance criteria

- `Way::lookup_with(&[resolver_with_json], "a b.example", deadline)` returns `Err`, and the words contain `is not a name to ask a resolver for`. It fails today.
- `Way::lookup("a&b.example", deadline)`, `Way::lookup("x#y.example", deadline)` and `Way::lookup("a%b.example", deadline)` each return `Err` for the same reason. Each fails today.
- `Way::lookup_with(&[resolver_with_wire_only], "a b.example", deadline)` still returns the same words, through `wire::query`. It passes today and must keep passing.
- `Way::lookup_with(&[resolver_with_json], "relay.example", deadline)` against the loopback stand-in still returns the addresses. It passes today and must keep passing.
- `Resolver::ips("a b.example", deadline)` still asks no resolver of DNS over HTTPS and still reports a reason that begins `the system resolver:` (the crate's words at `crates/pod-dns/src/order.rs:35`, reasons joined with `; ` at `order.rs:166`). It passes today and must keep passing.
- A test with `name = "relay.example"` and `name = "a-b_c.example"` on the JSON form shows the target `?name=relay.example&type=A`, so the encoding of fix 2 changes nothing for a safe name.
- `scripts/plant-each.sh` passes, and a plant that removes the new check from `ask_kept` fails the new test.

## Notes

- Related: issue #21 (no SOCKS5 datagram path) and issue #20 (the `Host` header of an IPv6 literal) are the other `pod-proxy` and `pod-dns` surface defects of this set. None of them touches this path.
- Related record entries: T-015 (`TODO/transport.md`), the import of `pod-dns`, is done. T-073, the naming of the DNS over HTTPS server that answered, is done. No entry records the name check of `Way::lookup`, so the fix is a new entry.
- The confidence is high for the code path and medium for the trigger. The code proves that `Way::lookup` applies no check and that the JSON target is not encoded. The trigger needs a consumer that passes an unsafe name to `Way::lookup`; `pod-dns` itself does not, because `Resolver::known` gates it. The public API allows it, and `crates/pod-dns/src/tests/cuts.rs:75-76` shows a consumer building a `Way` by hand.
- Not covered here: the HTTP/2 form's lack of a `User-Agent`. `h2::ask` sends only `accept` (`crates/pod-dns/src/h2.rs:103-105`), while `http::exchange` sends `Settings::user_agent` (`crates/pod-dns/src/get.rs:80-81`). Both the module comment of `settings.rs` and the crate README scope the field to a question over HTTP/1.1, so this is a documented limit and not a defect.
- Not covered here: whether a name with a byte beyond ASCII should be refused or encoded. `dns_safe` refuses it, and `pod_core::names::check_host` tells a user to give the ASCII form of a name (`crates/pod-core/src/names.rs:25-26`). This issue keeps that rule.

Verified against `main` at commit `a13014d`.
````

Comment of `Azathothas`, 2026-11-09T18:27:59Z:

````markdown
Fixed by T-091 in `e81f5f2`: `ask_kept` refuses a name that is not DNS-safe before any resolver sees it, and the JSON form of a DoH question percent-encodes the name. Tests: `refuses_a_name_that_changes_the_question`, `the_json_name_is_percent_encoded`; a plant that removes the check (`1959e37`) fails them. It ships in v0.8.0.
````

<a id="30"></a>

### #30: podcrates: the live workflow that AGENTS.md, docs/development.md and the pod-dns README name does not exist, so ten ignored live tests have no run

Opened 2026-11-07T15:57:01Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:36:12Z.
Entries: T-092.

````markdown
## Problem

Four documents of this repository say that a test marked `#[ignore]` for the network runs in a live workflow. No such workflow exists in `.github/workflows/`.

The documents:

- `AGENTS.md:117`: "Live tests run in `live.yml` on GitHub."
- `docs/development.md:47-49`: "A test of a live service is `#[ignore]` and runs in a live workflow."
- `crates/pod-dns/README.md:226`: podssh's `doh-live.yml` "moves to a live workflow of podcrates, which runs `cargo test -p pod-dns --test live_doh -- --ignored` with `POD_DNS_NAMES_PROXY` in place of `PODSSH_DOH_NAMES_PROXY`".
- `crates/pod-tls/tests/live_handshake.rs:9-10`: "runs in a live workflow (`cargo test -p pod-tls --all-features --test live_handshake -- --ignored`)".

The workflows that exist are `adoption.yml`, `ci.yml`, `deny.yml`, `fuzz.yml`, `nightly.yml`, `plants.yml`, `publish.yml`, `record-issues.yml`, `release.yml`, `secrets.yml` and `upstream.yml`. None runs a live test. `ci.yml:82` and `nightly.yml:41` both run `cargo test --locked --workspace --all-features`, which does not run a test marked `#[ignore]`. `nightly.yml:54,57,62,80,81` runs the `system_store` tests of `pod-tls` with `--ignored`, and those are the two steps of the system store that the `pod-tls` README counts separately, not the live tests.

Ten tests are therefore never run by CI:

- `crates/pod-tls/tests/live_handshake.rs:42,94,141,161,207`, five tests, each with the reason "live: the relay tcp.ssh.relay.ajam.dev:443, in a live workflow". `POD_TLS_LIVE=0` turns them into prints (`crates/pod-tls/tests/live_handshake.rs:32-33`).
- `crates/pod-dns/tests/live_doh.rs:31,63,85,100`, four tests, each with the reason "network: public DNS-over-HTTPS resolvers", the fourth also through a local proxy of names alone.
- `crates/pod-proxy/tests/mptcp.rs:153`, one test, with the reason "live: the relay's edge, from a Linux host that offers Multipath TCP".

`docs/design.md`, rule 11 of section 1, states the same rule a fifth time (`docs/design.md:71-72`): "A live test is `#[ignore]` and runs in a live workflow." Section 9 has a row for "the live and interop workflows of the moved code", with the note "Each moves with its crate" (`docs/design.md:466`). The row names podssh's `doh-live` and podnet's live steps as the things that move. It names no workflow of podcrates, so it does not contradict the tree, but it also does not say where they went.

## Why it matters

The five live tests of `pod-tls` and the four of `pod-dns` are the only checks of the parts of those crates that talk to a real peer. A live handshake test verifies the chain and the hostname against the real relay (`crates/pod-tls/tests/live_handshake.rs:37-42`). A live DNS over HTTPS test verifies that each default resolver's certificate verifies against its own address with the default trust and that each answers (`crates/pod-dns/tests/live_doh.rs:28-31`). The default resolver list is data of `pod-services` (`crates/pod-dns/src/doh.rs:241-243`), and the address of each endpoint is a fact with a source and a date (`crates/pod-services/services/cloudflare-doh.toml:13-22`). Nothing runs the check that the data is still true.

The `pod-dns` README states the commitment as a row of its adoption map, which is the hand-off to the consumer session. The row is a promise that a consumer can read and rely on. A promise with no workflow behind it is worse than no promise, because the next session reads the row and stops looking.

The `mptcp` live test is the only check that the edge of the relay takes a socket of Multipath TCP. `mptcp::probe` reads `/proc/sys/net/mptcp/enabled` (`crates/pod-proxy/src/mptcp.rs:47-52`), which is a property of the host, not of the code. The test needs a Linux host that offers it and egress to the relay's port 443, which is exactly the shape of a scheduled workflow and not of a unit test.

The gap is not silence. A change that breaks a live path leaves every push check green, and the first signal is a user report.

## Evidence

Read at commit `a13014d`, commit date 2026-11-06. No run was possible: the workflows run on GitHub, and no command here reaches them.

The list of workflows, from the tree:

```
adoption.yml  ci.yml  deny.yml  fuzz.yml  nightly.yml  plants.yml
publish.yml  record-issues.yml  release.yml  secrets.yml  upstream.yml
```

`grep -rn "live.yml" .github/ AGENTS.md docs/` gives sixteen lines in three files; one is the sentence in `AGENTS.md:117`, the rest are `docs/research/services/` citations of podnet's and podssh's own workflows. No file of that name exists in `.github/workflows/`.

`grep -rn "ignored" .github/workflows/` gives five hits, all in `nightly.yml` and all on the `system_store` test of `pod-tls` (`nightly.yml:54,57,62,80,81`). No workflow runs `live_handshake`, `live_doh` or the `mptcp` live test.

The tests and their reasons:

`crates/pod-tls/tests/live_handshake.rs:42`:

```rust
#[ignore = "live: the relay tcp.ssh.relay.ajam.dev:443, in a live workflow"]
```

`crates/pod-dns/tests/live_doh.rs:31`:

```rust
#[ignore = "network: public DNS-over-HTTPS resolvers"]
```

`crates/pod-proxy/tests/mptcp.rs:153`:

```rust
#[ignore = "live: the relay's edge, from a Linux host that offers Multipath TCP"]
```

The command the `pod-dns` README names for the missing workflow, with the stand-in it needs (`crates/pod-dns/tests/live_doh.rs:5-7`):

```sh
python3 scripts/box/proxy.py --listen 127.0.0.1:3129 --take names &   # podssh's
POD_DNS_NAMES_PROXY=http://127.0.0.1:3129 \
    cargo test -p pod-dns --test live_doh -- --ignored --nocapture
```

`scripts/box/proxy.py` does not exist in this repository either, which is a second, smaller part of the same row: the row moves the test and the tool that feeds it, and neither arrived.

The count of ten is the sum of the attributes above: five plus four plus one. The `pod-tls` README counts the same five as part of "7 ignored (5 live, 2 steps of the system store)" (`crates/pod-tls/README.md:81`), which agrees.

## Affected code path

- `AGENTS.md:117`: the sentence that names `live.yml`.
- `docs/design.md:71-72`: rule 11 of section 1, the same rule stated in the design.
- `docs/development.md:47-49`: the rule that a live test runs in a live workflow.
- `docs/design.md:466`: the workflow row for "the live and interop workflows of the moved code".
- `crates/pod-dns/README.md:226`: the adoption row that moves podssh's `doh-live.yml` here.
- `crates/pod-dns/tests/live_doh.rs:5-7,31,63,85,100`: the tests, the stand-in they need, and the proxy variable they read.
- `crates/pod-tls/tests/live_handshake.rs:9-10,32-33,42,94,141,161,207`: the tests and their offline switch.
- `crates/pod-proxy/tests/mptcp.rs:153`: the Multipath TCP live test.
- `.github/workflows/`: the eleven workflows, none of which runs a live test.
- `scripts/check-workflows.py:6-17`: the rules it checks, which are pinning, permissions and timeouts, and say nothing about a missing workflow.

## Suggested fix

1. Add `.github/workflows/live.yml`. Run it on a schedule and by `workflow_dispatch`, as `nightly.yml` does (`nightly.yml:9-12`). Give each step a `timeout-minutes` and keep the top level at `permissions: contents: read`, so `scripts/check-workflows.py` accepts it (`scripts/check-workflows.py:6-17`).
2. One step for each of the three suites, each with the network it needs and no secret:

```yaml
- name: The live handshake
  run: cargo test --locked -p pod-tls --all-features --test live_handshake -- --ignored --nocapture
- name: The live resolvers of DNS over HTTPS
  run: cargo test --locked -p pod-dns --all-features --test live_doh -- --ignored --nocapture
- name: Multipath TCP at the relay's edge
  run: cargo test --locked -p pod-proxy --all-features --test mptcp -- --ignored --nocapture live_the_relay_s_edge_answers_a_socket_of_mptcp
```

3. Port the stand-in proxy that the fourth `live_doh` test needs. The test reads `POD_DNS_NAMES_PROXY` and panics without it (`crates/pod-dns/tests/live_doh.rs:102`). Either move podssh's `scripts/box/proxy.py` into `scripts/` and name it in the row of `crates/pod-dns/README.md:226`, or write the stand-in as a test of `pod-testkit` behind its own feature, which is the direction `docs/design.md` gives for a stand-in that speaks bytes and HTTP only (`docs/design.md:162`).
4. Make the row of `docs/design.md:466` name the file, so the table and the tree agree: "the live and interop workflows of the moved code" becomes a row that names `live.yml` and the tests each step runs.
5. Add a check that the documents and the tree agree, so this cannot come back. `scripts/check-workflows.py` is the natural home: for each `*.yml` named in `AGENTS.md` and in `docs/`, one file exists in `.github/workflows/`. The rule is one line in the checker and one plant.
6. Give the workflow a plant, per the rule of `docs/development.md:41-43` that a new check is trusted only after it fails on a planted defect. The plant is a workflow file removed from the tree, and the checker must fail.

## Acceptance criteria

- `.github/workflows/live.yml` exists, `python3 -I scripts/check-workflows.py` accepts it, and a run of it executes the ten tests above.
- The five tests of `live_handshake`, the four of `live_doh` and the one of `mptcp` each report a result on a scheduled run, so a change that breaks a live path is visible without a user report.
- The fourth test of `live_doh` runs, which needs `POD_DNS_NAMES_PROXY` to name a proxy that the workflow starts, or a stand-in of `pod-testkit` that the test uses instead.
- `grep -rn "live.yml" AGENTS.md docs/` finds the file it names, and a plant that removes the file fails the new check.
- `scripts/plant-each.sh` passes with the new plant in it.

## Notes

- Related: none of the six filed `podcrates` issues (#20 to #26) covers a workflow. Issue #22 and #23 cover `scripts/check-sources.py` and the `SOURCES` record, which is the other tool whose documents and whose code name different things.
- Related record entries: T-007 (the workflows of podcrates) is done, T-017 (the fuzz workspace and its weekly workflow) is done, and T-050 (`pod-services`: the watches, their workflows and their measurement scripts) is open. T-050 is the entry that owns a scheduled run of a measurement; the live tests of the three crates are not part of it, because they test the crates and not the data files. The fix here is a new entry, or a line added to T-050 if the owner rules that one scheduled workflow carries both.
- The confidence is high. The tree has eleven workflows and none of them runs a live test, and four documents say that one does. The count of ten is a count of `#[ignore]` attributes whose reason names a live workflow or the network, and it agrees with the count in `crates/pod-tls/README.md:81`.
- What was not covered: whether podssh's `doh-live.yml` had more steps than the four tests that moved. The row of `crates/pod-dns/README.md:226` names one command, and this issue asks for that command and the two others, not for a reconstruction of podssh's workflow.
- What was not covered: the `nightly.yml` cross job runs each test binary under QEMU user mode (`nightly.yml:83-136`; the install of QEMU is at `113-115` and the run at `127-136`). A live test would fail there for want of egress, so `live.yml` must run on the ordinary runners and not in the cross matrix.

Verified against `main` at commit `a13014d`.
````

Comment of `Azathothas`, 2026-11-09T21:11:50Z:

````markdown
Done by T-092 (`b966f30`, `31fa6e3`, `aef0286`): `.github/workflows/live.yml` runs each day at 01:53 UTC and by dispatch (`contents: read`, a timeout, pinned actions) with `live_handshake`, `live_doh` (with `scripts/names-proxy.py`, the proxy of names, a reduced port of podssh's) and `mptcp`. The dispatched run 42699700554 on main was green on each step. `scripts/check-workflows.py` now refuses a workflow that `AGENTS.md` or `docs/` names and that does not exist; the plant `workflows-missing` is caught.
````

<a id="31"></a>

### #31: README.md: the state names milestone M0 and the first release, and the crate table omits pod-services, pod-hostprobe and the waves after M4

Opened 2026-11-07T15:57:03Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:37:06Z.
Entries: T-093.

````markdown
## Problem

`README.md` is the first document a reader of this repository opens. Two of its three sections name a state that the tree does not have.

The State section (`README.md:11-15`):

```
The work is in the record [TODO/](TODO/PROGRESS.md) (milestone M0, the
foundation, runs now). `pod-todo`, the checker of the record, exists. The
first release follows M0.
```

The tree is at version 0.7.0 (`Cargo.toml:9`), and `docs/releases/` holds `v0.1.0.md` through `v0.7.0.md`. `TODO/INDEX.md` counts 81 entries, 46 done (`TODO/INDEX.md:37-45`); the entry rows from `TODO/INDEX.md:47` give M0 complete, M1 open with T-016, T-041 and T-050, M2 to M4 open, M5 partial (T-040), M6 partial with six entries open and M7 open (T-062). `git log` on the clone gives `a13014d v0.7.0: keep-alive in the client of pod-proxy (T-077); Failure::io_cause and Class::NotFound (T-081)`.

The crates table (`README.md:17-25`) lists waves 0 to 4. The tree holds ten crates. Two of them are in no wave of the table: `pod-services` and `pod-hostprobe`. `pod-services` is a wave 1 crate in the design (`docs/design.md:174`), and `pod-hostprobe` is the first crate of wave M6 (`docs/design.md:268`). The table also omits the M6 and M7 waves entirely, so a reader who counts the table finds four waves where the design has seven.

The Documents table (`README.md:27-37`) is current: it names `AGENTS.md`, `docs/design.md`, `TODO/PROGRESS.md`, `docs/maintenance.md`, `docs/development.md`, `docs/decisions.md` and `SECURITY.md`, and each exists.

## Why it matters

The State section is the sentence a new session, a new consumer session and a visitor read to decide what this repository is. It says that the foundation runs now and that the first release has not happened. The opposite is true: seven releases have happened, the last on 2026-11-06, and the consumers take the crates by a git tag of this repository (`docs/decisions.md`, Delivery). A consumer session that reads the State section before its adoption patch looks for a crate list that does not name the crate it is taking.

The crate table is the map from a name to a wave. `pod-services` is missing from it, and `pod-services` is the crate that carries the relay and resolver data that `pod-dns` reads at run time (`crates/pod-dns/src/doh.rs:241-243`). A reader who looks for it in the README does not find it and concludes that the data is somewhere else.

The two omissions are not a formatting slip. Both are crates that arrived after the table was written, and both are named in `docs/design.md` section 4, which is the document the README points at for the list. The README is the one that drifted.

## Evidence

Read at commit `a13014d`, commit date 2026-11-06.

`README.md:11-15`:

```
## State

The work is in the record [TODO/](TODO/PROGRESS.md) (milestone M0, the
foundation, runs now). `pod-todo`, the checker of the record, exists. The
first release follows M0.
```

`README.md:19-25`:

```
| Wave | Crates |
| --- | --- |
| 0 | `pod-todo` (exists), `pod-core`, `pod-testkit` |
| 1 | `pod-identity`, `pod-term`, `pod-tls`, `pod-proxy`, `pod-dns`, `pod-ws` |
| 2 | `pod-quic`, `pod-session`, `pod-e2e`, `pod-wormhole`, `pod-netstack`, `pod-wg`, `pod-relay` |
| 3 | `pod-transit`, `pod-warp`, `pod-cloudflare` |
| 4 | `pod-derp`, `pod-piping`, `pod-opentunnel`, `pod-acme`, `pod-egress`, `pod-relay-serve`, `pod-iroh`, `pod-tor`, `pod-ts` |
```

The tree, from `ls crates/`: `pod-core`, `pod-dns`, `pod-hostprobe`, `pod-identity`, `pod-proxy`, `pod-services`, `pod-term`, `pod-testkit`, `pod-tls`, `pod-todo`. Two of the ten are absent from the table: `pod-services` and `pod-hostprobe`.

The releases, from `ls docs/releases/`: `v0.1.0.md`, `v0.2.0.md`, `v0.3.0.md`, `v0.4.0.md`, `v0.5.0.md`, `v0.6.0.md`, `v0.7.0.md`. Seven files.

The version, from `Cargo.toml:9`: `version = "0.7.0"`.

The record, from `TODO/INDEX.md:37-45`:

```
**81 entries: 33 open, 2 partial, 0 blocked, 46 done.**
| P0 | 0 | 0 | 0 | 2 | 2 |
| P1 | 13 | 0 | 0 | 21 | 34 |
```

`TODO/ROADMAP.md` names the milestones M0 to M7 (headings at 8, 15, 21, 26, 30, 36, 41 and 47), and `TODO/todo.toml:8` names the same seven, which is the list `docs/design.md` section 4 uses for M6 and M7.

Where each missing crate sits in the design:

- `pod-services`, wave 1: `docs/design.md:174`, "`pod-services` | the owner's ruling of 2026-11-05: the relays and the services of other parties that podssh and podnet hold in their code (relay lists, DoH resolvers, STUN, DERP and iroh relays, piping and mailbox servers, Cloudflare and WARP endpoints, and the rest), with the code, the scripts and the workflows that measure or watch them."
- `pod-hostprobe`, wave M6: `docs/design.md:268`, "`pod-hostprobe` | podvm `crates/podvm-probe` (part: one disposable child for each probe, the errno and never a boolean, \"could not run\" as a third state, the raw system calls)".

## Affected code path

- `README.md:11-15`: the State section, which names M0 and a first release that has not happened.
- `README.md:17-25`: the crates table, which omits `pod-services` and `pod-hostprobe` and stops at wave 4.
- `README.md:27-37`: the Documents table, which is current and is the model for the other two.
- `docs/design.md:174` and `docs/design.md:268`: the rows that name the two missing crates, and the source of truth the README should agree with.
- `Cargo.toml:9` and `docs/releases/`: the version and the seven release documents that contradict the State section.

## Suggested fix

1. Rewrite the State section so it names what the tree holds. One paragraph, with the version and the record as its two facts, and no date that a reader must trust:

```
## State

Version 0.7.0 of the workspace. The work is in the record
[TODO/](TODO/PROGRESS.md): 81 entries, 46 done; M0 complete, M1 open
with T-016, T-041 and T-050, M2 to M4 open, M5 partial (T-040), M6
partial with six entries open, M7 open (T-062). The consumers take each
crate by a git tag of this repository, and `docs/releases/` holds one
document for each release.
```

2. Add the two missing rows to the crates table and the two missing waves, in the order of `docs/design.md` section 4:

```
| 1 | `pod-identity`, `pod-term`, `pod-tls`, `pod-proxy`, `pod-dns`, `pod-ws`, `pod-services` |
| 6 | `pod-hostprobe`, `pod-oci`, `pod-extract`, `pod-rootfs`, `pod-enter`, `pod-supervise`, `pod-guest` |
| 7 | `pod-microvm`, `pod-sud`, `pod-confine`, `pod-netlab`, `pod-pcap`, `pod-sandprobe` |
```

3. Mark the rows that are design and not tree, so the table stays true as the waves land. `docs/design.md:291-293` already separates the names held with no crate from the crates, so the table can carry one column for it, or one sentence under the table.

4. Give the README a check, so the next drift is caught. `cargo todo check` reads the documents that `TODO/todo.toml` names (`TODO/todo.toml:22`), and `README.md` is one of them. Add a test to `crates/pod-todo` that reads the crates table of `README.md` and compares it with the members of the workspace, or add a line to `scripts/check-size.py`'s sibling in `scripts/` that does the same. Either way the check fails when a crate lands with no row.

5. Keep the Documents table as it is, and add `docs/HANDOFF.md` and `docs/session-protocol.md` to it, since both exist and `docs/HANDOFF.md` is named by `AGENTS.md:121` and `docs/maintenance.md:10-11`, while `docs/session-protocol.md` is named by `docs/decisions.md` (Q5).

## Acceptance criteria

- The State section names the version of `Cargo.toml` and the counts of `TODO/INDEX.md`, and no sentence in it says that the first release follows M0.
- Each directory of `crates/` has a row in the crates table, and the table names the waves that `docs/design.md` section 4 names.
- A plant that adds a crate directory with no row in the table fails the new check, and `scripts/plant-each.sh` runs that plant.
- The Documents table names each file of `docs/` that a session is told to read, and `docs/HANDOFF.md` and `docs/session-protocol.md` are in it.
- A reader who starts at `README.md` and looks for `pod-services` finds it, and finds the wave it belongs to.

## Notes

- Related: issue #22 (`SOURCES`: the hash is a git blob id) and issue #23 (`check-sources.py` and a default branch that is not `main`) are the other two documentation defects of this repository. This one is about the top-level README, and it is the one a reader meets first.
- Related record entries: T-002 (the record, the design and the procedures of podcrates) is done, and it wrote these documents. No entry owns the README's state, so the fix is a new entry or a line of T-002's upkeep.
- The confidence is high. Every claim is a comparison of a line of `README.md` with a file of the tree, and the tree is at a single commit.
- What was not covered: `TODO/PROGRESS.md` and `TODO/ROADMAP.md` are the record's own statements of state, and they are current. This issue is about the README only.
- What was not covered: the crates table of `docs/design.md` section 4 is also a list, and it is the authority. This issue does not ask to change it, only to make the README agree with it.

Verified against `main` at commit `a13014d`.
````

Comment of `Azathothas`, 2026-11-09T21:24:47Z:

````markdown
Done (T-093), commits 0fb38ee and 99736fa. README.md has the new State (version 0.8.0, the releases) and the table of each crate and wave. scripts/check-design-paths.py checks that each crates/* name is in the table; the plant readme-crate-missing catches it. Record commit: 33e79a5.
````

<a id="32"></a>

### #32: docs/design.md: the repository table names five scripts that do not exist and omits twelve that do

Opened 2026-11-07T15:57:04Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:33:23Z.
Entries: T-094.

````markdown
## Problem

`docs/design.md`, section 2, has a table of the repository, one row for each top-level path. The `scripts/` row (`docs/design.md:88`) names sixteen script names plus `plants/` and `zig-mirrors.txt`. Five of the sixteen do not exist. Twelve scripts that do exist are not in the row.

Named and absent:

- `check-vendored.py`. Not in `scripts/`. The weekly check of a fork in `vendor/` is named by call C12 of `docs/decisions.md` as podssh's `check-vendored.py`, and no crate of this repository has a fork in `vendor/` yet, so the script has not been written.
- `plant.sh`. Not in `scripts/`. `scripts/plant-each.sh` is there.
- `release.sh`. Not in `scripts/`. `release.yml` is the workflow that does the work (`docs/design.md:462`).
- `fake-*.py`, "the stand-in servers of the moved tests". Not in `scripts/` and not anywhere in the tree.
- `check-relay-spec.py`. Not in `scripts/`. T-047, the weekly watch of the relay contract, is open, and its home is `pod-relay`.

Present and not named:

- `scripts/adoption.sh`, which `adoption/README.md` names as the way to run one trial.
- `scripts/check-consumer-toolchains.py`, which `adoption/README.md` names as the check of each consumer's pinned toolchain.
- `scripts/check-crates-io-names.py`, which `docs/maintenance.md` names as the check of each name on crates.io.
- `scripts/check-zig-mirrors.py`, which `docs/maintenance.md` names as the daily compare of the mirror list.
- `scripts/pull-image.sh`.
- `scripts/secrets-report.py`.
- `scripts/agent/new-issues.py`, `org-issues.py`, `runs.py`, `secrets_like.py`, `togit.sh` and `watch-org.sh`, which the row's `agent/` entry does not list. The row names three of the nine files of `scripts/agent/`.

The `docs/` row (`docs/design.md:87`) has the same defect in a smaller form: it names `design.md`, `decisions.md`, `development.md`, `maintenance.md` and `releases/`, and omits `HANDOFF.md`, `session-protocol.md` and `research/`. `docs/maintenance.md:8-11` tells a session to read `docs/HANDOFF.md` first, and `docs/decisions.md` (Q5) names `docs/session-protocol.md` as the text for each repository of PodUtils.

## Why it matters

The repository table is the map of the tree. A session that looks for `check-vendored.py` to add a fork to `vendor/` finds a document that says it is there and a tree that says it is not, and spends a step on the difference. A session that looks for the stand-in servers of the moved tests, `fake-*.py`, looks for a thing that was never written, and does not learn that the stand-ins live in `pod-testkit` behind features (`docs/design.md:162`).

The twelve omissions are the more expensive half. `scripts/adoption.sh` and `scripts/check-consumer-toolchains.py` are the two scripts a consumer session runs, and both are named by `adoption/README.md`, which is the hand-off document. `scripts/check-crates-io-names.py` and `scripts/check-zig-mirrors.py` are named by `docs/maintenance.md`, which is the procedure document. A reader who trusts the design table to be complete concludes that those checks do not exist and runs the adoption trial without them.

The same class of defect is already filed for podnet as issue #10 of that set, "the research documents cite paths that no longer exist". The rule it establishes applies here: a document that names a path is making a claim that a reader will act on.

## Evidence

Read at commit `a13014d`, commit date 2026-11-06.

`docs/design.md:87-88`:

```
| `docs/` | `design.md`, `decisions.md`, `development.md`, `maintenance.md`, `releases/` |
| `scripts/` | `agent/` (`check.sh`, `watch-issues.sh`, `watch-runs.sh`); `cloud-setup.sh` (zig, cargo-zigbuild, cargo-deny, the targets); `fetch-zig.sh` with `zig-mirrors.txt`; `retry.sh`; `binfmt.sh`; `check-size.py`; `check-static.sh`; `check-sources.py`; `check-vendored.py`; `check-workflows.py`; `check-github-numbers.py`; `plant.sh`, `plant-each.sh`, `plants/`; `fuzz.sh`; `release.sh`; the stand-in servers of the moved tests (`fake-*.py`); `check-relay-spec.py` |
```

The tree, from `ls scripts/`:

```
agent                         adoption.sh               binfmt.sh
check-consumer-toolchains.py  check-crates-io-names.py  check-github-numbers.py
check-size.py                 check-sources.py          check-static.sh
check-workflows.py            check-zig-mirrors.py      cloud-setup.sh
fetch-zig.sh                  fuzz.sh                   plant-each.sh
plants                        pull-image.sh             retry.sh
secrets-report.py             zig-mirrors.txt
```

From `ls scripts/agent/`:

```
check.sh  new-issues.py  org-issues.py  runs.py  secrets_like.py  togit.sh
watch-issues.sh  watch-org.sh  watch-runs.sh
```

Nine files, of which the row names three.

From `ls docs/`: `HANDOFF.md`, `decisions.md`, `design.md`, `development.md`, `maintenance.md`, `releases`, `research`, `session-protocol.md`. Eight entries, of which the row names five.

Where the omitted scripts are named by other documents:

- `adoption/README.md:27`: "`sh scripts/adoption.sh CONSUMER CRATE` runs one trial".
- `adoption/README.md:63-65`: "`python3 -I "$PODCRATES/scripts/check-consumer-toolchains.py"` (adoption.sh sets `PODCRATES` to this tree)".
- `docs/maintenance.md:75-76`: "`check-crates-io-names.py`: each name of `docs/design.md`, section 4, on crates.io with the repository of podcrates (GitHub #1)".
- `docs/maintenance.md:177-178`: "The job `mirrors` of `upstream.yml` compares the mirror list with ziglang.org's each day (`scripts/check-zig-mirrors.py`)".

Where the absent scripts are recorded as work that has not landed:

- `docs/decisions.md`, call C12: "The forks go into `vendor/` with their patches, their upstream commit and a weekly check (podssh `check-vendored.py`)". No `vendor/` directory exists.
- `TODO/INDEX.md:95`: "T-047 | P1 | S | M2 | chore | open | The weekly watch of the relay contract, in `pod-relay`". `check-relay-spec.py` is the tool of that entry, and `pod-relay` is not in the tree.

## Affected code path

- `docs/design.md:87`: the `docs/` row, which omits three of the eight entries of `docs/`.
- `docs/design.md:88`: the `scripts/` row, which names five absent scripts and omits twelve present ones.
- `docs/design.md:162`: the row of `crates/pod-testkit`, which is the source of the `fake-*.py` claim, and which says that a stand-in speaks bytes and HTTP only and takes no type of a pod crate.
- `adoption/README.md:27` and `adoption/README.md:63-65`: the two documents that name the two scripts the design row omits.
- `docs/maintenance.md:75-76` and `docs/maintenance.md:177-178`: the two documents that name two more.
- `TODO/INDEX.md:95`: T-047, open, the entry that owns `check-relay-spec.py`.
- `scripts/check-workflows.py:11-19`: the checker of the workflows, which is the model for a checker of the repository table.

## Suggested fix

1. Rewrite the `scripts/` row from the tree, and mark the two entries that are planned rather than present. Split the row in two so a reader can tell them apart:

```
| `scripts/` | `agent/` (`check.sh`, `new-issues.py`, `org-issues.py`, `runs.py`, `secrets_like.py`, `togit.sh`, `watch-org.sh`, `watch-issues.sh`, `watch-runs.sh`); `adoption.sh`; `binfmt.sh`; `check-consumer-toolchains.py`; `check-crates-io-names.py`; `check-github-numbers.py`; `check-size.py`; `check-sources.py`; `check-static.sh`; `check-workflows.py`; `check-zig-mirrors.py`; `cloud-setup.sh`; `fetch-zig.sh` with `zig-mirrors.txt`; `fuzz.sh`; `plant-each.sh`, `plants/`; `pull-image.sh`; `retry.sh`; `secrets-report.py` |
| `scripts/` (planned) | `check-vendored.py` with `vendor/` (call C12); `check-relay-spec.py` (T-047); the stand-in servers of the moved tests, which are features of `pod-testkit` instead (`docs/design.md`, section 4) |
```

2. Fix the `docs/` row the same way: name all eight entries, and put `research/` and `releases/` in the row that already exists.

3. Add a check that the table and the tree agree, so the next edit to `scripts/` cannot leave the document behind. `scripts/check-workflows.py` is the model: a small Python checker that reads the row of `docs/design.md`, extracts each name in backticks that looks like a path, and reports the ones that do not exist. It reports only, and never fails on a name that the "planned" row carries. Exit 1 with one line per absent path, as `check-workflows.py` does (`scripts/check-workflows.py:16`).

4. Run the new checker from `scripts/agent/check.sh`, next to `check-size.py` and `check-sources.py`, and give it a plant that deletes a script and must fail the run.

5. Keep the claim about the stand-in servers out of the table until they exist. The design already says where a stand-in lives (`docs/design.md:162`), so the row can say that and be true.

## Acceptance criteria

- Each name in the `scripts/` and `docs/` rows of `docs/design.md` resolves to a file or a directory of the tree, or is in the planned row.
- Each file of `scripts/`, of `scripts/agent/` and of `docs/` appears in one of the rows.
- `python3 -I scripts/check-design-paths.py` (or the equivalent line in an existing checker) exits 0 on the tree as it stands after the fix, and exits 1 with one line per absent path when a name is added that does not resolve.
- `scripts/agent/check.sh` runs the new check, and `scripts/plant-each.sh` includes a plant that removes a script and fails it.
- No document of the repository names `plant.sh`, `release.sh`, `check-vendored.py`, `check-relay-spec.py` or `fake-*.py` as a script of `scripts/`. `docs/design.md:463` names `check-vendored.py` as a step of `upstream.yml` and `docs/research/services/podssh.md:128,131,148,174` names `check-relay-spec.py` as podssh's own, and neither says it is a script of this repository's `scripts/`.

## Notes

- Related: issue #22 and issue #23 are the other two documentation and tooling defects of this repository, and issue #10 of the podnet set is the same class of defect in that repository's research documents.
- Related record entries: T-002 (the record, the design and the procedures) is done and wrote the table. T-047 is open and owns `check-relay-spec.py`. Call C12 of `docs/decisions.md` owns `check-vendored.py` and `vendor/`, and no entry has started it. The fix of the table is a documentation entry, and the two planned scripts stay with their own entries.
- The confidence is high. Every claim is a name in a line of `docs/design.md` compared with a directory listing at one commit.
- What was not covered: `docs/design.md` section 9's workflow table (`docs/design.md:457-465`) names ten workflow files and omits `publish.yml`, which appears only at `docs/design.md:489`. The tree has eleven workflows, so that table is short by one. It is not part of this issue.
- What was not covered: `adoption/README.md` and `docs/maintenance.md` are current about the scripts they name. The defect is only that the design table, which a reader takes as the complete map, disagrees with them.

Verified against `main` at commit `a13014d`.
````

Comment of `Azathothas`, 2026-11-09T21:24:49Z:

````markdown
Done (T-094), commit 0fb38ee. The repository table of docs/design.md matches the tree. scripts/check-design-paths.py checks it, runs from scripts/agent/check.sh and ci.yml, and has two plants (design-path-missing, design-script-unlisted). Record commit: 33e79a5.
````

<a id="33"></a>

### #33: static-probe: pod-proxy's `blocking` is the one feature with a consumer that the static probe does not link, so the twelve targets never build it

Opened 2026-11-07T15:57:05Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:36:26Z.
Entries: T-095.

````markdown
## Problem

`docs/design.md`, section 7, states the rule for the static probe (`docs/design.md:354-355`): "`examples/static-probe` depends on each crate with each feature and calls one function of each." The manifest repeats it as a comment (`examples/static-probe/Cargo.toml:11`): "Each crate of the workspace, with each feature (docs/design.md, section 7)."

The manifest turns on every feature of every crate but one. `pod-proxy` has three features, `blocking`, `ech` and `fuzzing` (`crates/pod-proxy/Cargo.toml:10-22`). The probe names `ech` (`examples/static-probe/Cargo.toml:17`):

```toml
pod-proxy = { workspace = true, features = ["ech"] }
```

`blocking` is absent. It is the feature that podvm takes: `adoption/README.md:42-44` records "podvm ... `pod-proxy` with `blocking` (podvm `b1138c2`) and its streamed client for the registry (podvm `06f2427`)", and call C20 of `docs/decisions.md` is the ruling that gives `pod-proxy` the feature.

The consequence is exact. The `static` job of `ci.yml` builds the probe in release on twelve targets (`ci.yml:113-125`), four of them not built by cargo alone: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`. None of those twelve builds compiles `crates/pod-proxy/src/blocking.rs`, because the probe is the only thing that job builds.

`fuzzing` is also absent, and that absence is correct: its comment says "No consumer turns this on" (`crates/pod-proxy/Cargo.toml:22`). `blocking` has a consumer.

## Why it matters

`pod-proxy`'s blocking face is the face podvm's registry client and its relay legs use. It holds `blocking::Dialer`, `blocking::Client` and `blocking::Streamed` (`crates/pod-proxy/README.md:105`), and it runs each call on a private current-thread runtime (`crates/pod-proxy/src/blocking.rs:28-31`). It is a large addition to a consumer's binary: T-063 measured a static musl program that makes one HTTPS GET at 1,710,144 bytes with the blocking face, against 1,376,128 without it, a delta of 334,016 bytes; the record's `+390 KiB` is measured from the rustls baseline of 1,310,800 bytes (`TODO/transport.md:1005-1010`).

The static check exists to prove rule 1 of the design, that each crate links into a static binary on each target of the consumers (`docs/design.md:21-24`). A feature that the check does not compile is a feature whose targets are unproven. The unit tests of the blocking face run on Linux x86_64 through `cargo test --workspace --all-features` (`ci.yml:82`), and `tests/blocking.rs` is gated on the feature (`crates/pod-proxy/Cargo.toml:62-64`), so the code is compiled and tested on one target. The other eleven targets, and the release profile with its thin LTO and one codegen unit (`Cargo.toml:97-100`), are not covered for it.

The specific risk is not hypothetical for this feature. The blocking face moves a tokio socket out of its runtime with `into_std` and back (`crates/pod-proxy/src/blocking.rs:130-134`), drives a proxy command's pipes on that runtime with a bounded wait (`crates/pod-proxy/src/blocking.rs:245-250`), and holds a runtime that shuts down in the background so a drop does not wait for a name lookup (`crates/pod-proxy/src/blocking.rs:47-53`). Each of those is the kind of code whose link and codegen behaviour differs per target, and each is what the static probe is for.

## Evidence

Read at commit `a13014d`, commit date 2026-11-06. No build was run: the workspace holds no compiled artifact of `static-probe` (`target/debug` holds only the `pod-todo` artifacts, built for a Windows target).

The manifest, `examples/static-probe/Cargo.toml:11-20`:

```toml
# Each crate of the workspace, with each feature (docs/design.md, section 7).
[dependencies]
pod-core = { workspace = true }
pod-dns = { workspace = true, features = ["ech"] }
pod-hostprobe = { workspace = true }
pod-identity = { workspace = true }
pod-proxy = { workspace = true, features = ["ech"] }
pod-services = { workspace = true, features = ["overlay"] }
pod-term = { workspace = true }
pod-tls = { workspace = true, features = ["pure", "rsa", "ech"] }
```

The features of `pod-proxy`, `crates/pod-proxy/Cargo.toml:10-22`:

```rust
[features]
default = []
# The blocking face (`pod_proxy::blocking`): the dial of a synchronous
# consumer, on a private current-thread runtime, the same code as the async
# face.
blocking = []
# The GET client seals its hello with Encrypted Client Hello ...
ech = ["pod-tls/ech"]
# The SOCKS5 exchange with a scripted proxy (`fuzz_exchange`) ...
fuzzing = []
```

The targets the probe is built for, `ci.yml:113-125`:

```yaml
        include:
          - { target: x86_64-unknown-linux-musl, runner: ubuntu-24.04, zig: true }
          - { target: aarch64-unknown-linux-musl, runner: ubuntu-24.04, zig: true }
          - { target: armv7-unknown-linux-musleabihf, runner: ubuntu-24.04, zig: true }
          - { target: arm-unknown-linux-musleabihf, runner: ubuntu-24.04, zig: true }
          - { target: riscv64gc-unknown-linux-musl, runner: ubuntu-24.04, zig: true }
          - { target: i686-unknown-linux-musl, runner: ubuntu-24.04, zig: true }
          - { target: loongarch64-unknown-linux-musl, runner: ubuntu-24.04, zig: true }
          - { target: powerpc64le-unknown-linux-musl, runner: ubuntu-24.04, zig: true }
          - { target: aarch64-apple-darwin, runner: macos-15, zig: false }
          - { target: x86_64-apple-darwin, runner: macos-15-intel, zig: false }
          - { target: x86_64-pc-windows-msvc, runner: windows-2025, zig: false }
          - { target: aarch64-pc-windows-msvc, runner: windows-11-arm, zig: false }
```

The steps that build and check it, `ci.yml:146-151` and `ci.yml:160-167`:

```yaml
      - name: Build the probe (zig)
        if: matrix.zig
        run: cargo zigbuild --locked --release --target ${{ matrix.target }} -p static-probe
      - name: Build the probe
        if: '!matrix.zig'
        run: cargo build --locked --release --target ${{ matrix.target }} -p static-probe
      - name: The probe is static
        run: |
          set -eu
          exe=target/${{ matrix.target }}/release/static-probe
          sh scripts/check-static.sh "$exe"
```

The probe calls one function of each crate (`examples/static-probe/src/main.rs:1-4`): "A binary that links each crate of podcrates and calls one function of each, so that the linker keeps them." It calls `pod_proxy::Dialer::new` (`examples/static-probe/src/main.rs:17`), and `Dial::label`, `Dial::names_inside` and `mptcp::probe` (`examples/static-probe/src/main.rs:36-42`), all of the async face. No function of `pod_proxy::blocking` is called.

The measured size that the feature carries, `TODO/transport.md:1007-1010`:

```
The size of a static musl program (release, LTO, stripped) that makes one
HTTPS GET: rustls with ring and webpki-roots 1,310,800 bytes; with
`pod-tls` and no tokio 1,376,128 (+64 KiB); with `pod-proxy`'s
`blocking` (tokio, the proxies, the client) 1,710,144 (+390 KiB).
```

## Affected code path

- `examples/static-probe/Cargo.toml:11`: the comment that states the rule the manifest breaks.
- `examples/static-probe/Cargo.toml:17`: the `pod-proxy` line, with `ech` and without `blocking`.
- `examples/static-probe/src/main.rs:17,36-42`: the calls of the probe, all of the async face.
- `crates/pod-proxy/Cargo.toml:15`: the `blocking` feature.
- `crates/pod-proxy/src/blocking.rs:28-31,47-53`: the private runtime and its background shutdown, the code the probe does not link.
- `crates/pod-proxy/src/blocking.rs:130-134`: `to_std_tcp`, which moves a tokio socket out of its runtime.
- `crates/pod-proxy/src/blocking.rs:245-250`: `bounded_on`, the bounded wait on the runtime for a proxy command.
- `crates/pod-proxy/README.md:105`: the feature row of the README, which is the claim a consumer reads.
- `docs/design.md:354-355`: the rule.
- `ci.yml:113-167`: the twelve targets and the steps that build and check the probe.
- `adoption/README.md:42-44`: the record that podvm took `pod-proxy` with `blocking`.

## Suggested fix

1. Add the feature to the manifest:

```toml
pod-proxy = { workspace = true, features = ["ech", "blocking"] }
```

2. Call one function of the blocking face, so the linker keeps it and the probe proves it links. Add to `examples/static-probe/src/main.rs`, beside the async calls:

```rust
let blocking = pod_proxy::blocking::Dialer::new(settings, std::sync::Arc::new(pod_proxy::resolve::System::new()))
    .expect("a blocking dialer");
let line = format!("pod-proxy blocking: {}", blocking.proxy_at("probe.example", 443).is_ok());
```

`blocking::Dialer::new` returns `io::Result<Dialer>` (`crates/pod-proxy/src/blocking.rs:71-73`), and `proxy_at` is a synchronous call that needs no network (`crates/pod-proxy/src/blocking.rs:87-89`). A call that makes a connection would need the network, which the static job does not have.

3. Keep `fuzzing` out, and say why in the comment of the manifest, so the next session does not add it: "No consumer turns this on."

4. Give the rule a check, so a feature that lands with no probe line is caught. A short Python script that reads `crates/*/Cargo.toml` for the `[features]` keys and `examples/static-probe/Cargo.toml` for the features each dependency names, and reports each feature of a library crate that the probe does not turn on, with an allowance list for the ones that are not for a consumer. Run it from `scripts/agent/check.sh` next to `check-size.py`, and give it a plant that adds a feature with no probe line.

5. Fix the two lines of `docs/development.md:25-26` while here. They name a static build as `cargo zigbuild --release --target x86_64-unknown-linux-musl`, with no `-p static-probe`, which builds the whole workspace. The command of `TODO/foundation.md:199` has the `-p static-probe` that the document lacks.

## Acceptance criteria

- `grep blocking examples/static-probe/Cargo.toml` finds the feature, and the probe calls at least one function of `pod_proxy::blocking`.
- The `static` job of `ci.yml` builds `crates/pod-proxy/src/blocking.rs` in release on each of the twelve targets, and `scripts/check-static.sh` still passes on each.
- A plant that removes `blocking` from the probe manifest fails the new check, and `scripts/plant-each.sh` runs that plant.
- The new check reports every feature of every library crate that the probe does not turn on, with an allowance list that names `fuzzing` and its reason.
- `docs/development.md:25-26` names `-p static-probe`, matching `TODO/foundation.md:199`.
- The measured size of the probe on `x86_64-unknown-linux-musl` is written in the Done section of the entry, as T-004 did for the first probe (`TODO/foundation.md:209-215`), so the delta of the blocking face is on record.

## Notes

- Related: issue #20 (the `Host` header of an IPv6 literal) and issue #21 (no SOCKS5 datagram path) are the other `pod-proxy` defects of this set. Neither touches the blocking face.
- Related record entries: T-004 (the static probe on each target) is done and wrote the probe. T-063 (the synchronous face for podvm) is done and measured the size of the blocking face, but its Done section records no probe line (`TODO/transport.md:1005-1010`). T-045 (the adoption trials check the static binaries of the consumer) is done and covers the consumer's binary, which is a different artifact from this probe. The fix is a line of a new entry, or a reopening of T-063's upkeep if the owner rules so.
- The confidence is high for the fact and medium for the risk. The fact is a comparison of two manifests at one commit. The risk, that the blocking face fails to link static on a target that cargo alone does not build, is not measured here, and this issue asks for the measurement rather than asserting a failure.
- What was not covered: `pod-tls`'s blocking handshake, `tls_over_blocking`, is available with the default features and is therefore already compiled by the probe (`crates/pod-tls/src/wrap.rs:24`). No feature of `pod-tls` is missing from the probe.
- What was not covered: `pod-dns`'s `ech` feature is turned on by the probe, and `pod-services`' `overlay` is turned on. Both are complete.

Verified against `main` at commit `a13014d`.
````

Comment of `Azathothas`, 2026-11-09T21:11:51Z:

````markdown
Done by T-095 (`42fb7e2`, `a63b14b`, `3f430e1`): `static-probe` turns on `pod-proxy/blocking` and calls `blocking::Dialer::new` and `proxy_at`; a new `examples/static-probe-lean` builds `pod-core` and `pod-tls` with no default features (no tokio), checked in its own command of `ci.yml`. `scripts/check-probe.py` (in the `lint` job) refuses a feature of a library crate that no probe turns on and no allowance names, and refuses tokio in the lean probe; the plants `probe-feature-missing` and `probe-lean-tokio` are caught. `docs/development.md` names `-p static-probe`.
````

<a id="34"></a>

### #34: pod-proxy: the README's settings table lists four of the six http:// variables of each rules list, and no test pins the two it leaves out

Opened 2026-11-07T15:57:06Z by `Nemo-010`. Source: the capture of the Wayback Machine of 2026-11-07T17:33:23Z.
Entries: T-096.

````markdown
## Problem

`pod-proxy` holds two lists of the variables that name the proxy of a request of plain `http://`, and each has six entries (`crates/pod-proxy/src/env.rs:44-45` and `crates/pod-proxy/src/env.rs:52-53`):

```rust
pub const HTTP_PROXY_VARS: [&str; 6] =
    ["http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY", "https_proxy", "HTTPS_PROXY"];

pub const HTTP_PROXY_VARS_UPPER_FIRST: [&str; 6] =
    ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy", "HTTPS_PROXY", "https_proxy"];
```

The README's settings table, which is the adoption map a consumer session builds its `Rules` from, lists four of the six for each (`crates/pod-proxy/README.md:120`):

```
| `Rules::http_proxy_vars` | the variables of a request of plain `http://`, in their order | `HTTP_PROXY_VARS` (the default): `http_proxy`, `HTTP_PROXY`, `all_proxy`, `ALL_PROXY` | `HTTP_PROXY_VARS_UPPER_FIRST`: `HTTP_PROXY`, `http_proxy`, `ALL_PROXY`, `all_proxy` |
```

The two entries the row leaves out are `https_proxy` and `HTTPS_PROXY`, the last two of each list. They are the ones that carry the fallback: a host that names only the proxy of `https://` keeps it for `http://`. The prose under the table states that fallback for the default list and for curl's list, and says nothing about podnet's (`crates/pod-proxy/README.md:142`).

The behaviour is real and it is tested for the default list only. `crates/pod-proxy/src/env_tests.rs:224-227` asserts that a host with only `HTTPS_PROXY` set still gets a proxy for `http://` under the default rules, and that curl's list gives none. No test asserts the same for `HTTP_PROXY_VARS_UPPER_FIRST`, so the fallback in podnet's list is unpinned.

## Why it matters

The settings table is the row a consumer session copies. A session that builds podnet's `rules()` from the row gets four variables, and a podnet host that sets only `HTTPS_PROXY` and makes a request of plain `http://` goes direct, where the crate would have sent it through the proxy. That is a silent change of behaviour at adoption, in the direction that breaks a restricted host: the proxy is often the only way out, which is the reason the fallback exists.

The direction of the error matters for the second half. The row names the two lists side by side and gives them the same shape, four entries each. A reader takes the two lists to differ only in the order of the case, which is what the podnet column of the neighbouring rows says for `proxy_vars` and `no_proxy_vars` (`crates/pod-proxy/README.md:119`). In fact the two lists also share the two https entries at the end, and that shared part is the part the row drops.

The adoption map of the same README states the fallback once more, in the row of podvm: "`HTTPS_PROXY` alone still serves such a request (the last of the default list)" (`crates/pod-proxy/README.md:399`). That row is about a consumer whose rules are the default, so it is true. The gap is the settings row at `crates/pod-proxy/README.md:120` and the prose at `crates/pod-proxy/README.md:142`, which state the fallback for the default list and for curl's, and not for podnet's, so a session that builds podnet's `Rules` from the table has no sentence to read.

## Evidence

Read at commit `a13014d`, commit date 2026-11-06. No run was possible: the workspace holds no compiled test binary for `pod-proxy` (`target/debug` holds only the `pod-todo` artifacts, built for a Windows target).

The constants, `crates/pod-proxy/src/env.rs:38-45` and `crates/pod-proxy/src/env.rs:51-53`, with the comment that states the fallback:

```rust
/// The variables of the proxy of a request of plain `http://`, in the order
/// that they are read: lower case first, as curl reads `http_proxy`; the
/// proxy of `https://` last, so that a host that names only that one keeps
/// its proxy for `http://` too, as the dial did before. A consumer that runs
/// as a CGI program takes [`HTTP_PROXY_VARS_LOWER`]: there a client of the
/// server sets `HTTP_PROXY` with its header `Proxy:`.
pub const HTTP_PROXY_VARS: [&str; 6] =
    ["http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY", "https_proxy", "HTTPS_PROXY"];
```

```rust
/// [`HTTP_PROXY_VARS`] with the upper case first (podnet).
pub const HTTP_PROXY_VARS_UPPER_FIRST: [&str; 6] =
    ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy", "HTTPS_PROXY", "https_proxy"];
```

The row of the README, `crates/pod-proxy/README.md:120`, as quoted in the Problem section.

The prose that states the fallback for the default list and for curl's, `crates/pod-proxy/README.md:142`:

```
| a request of plain `http://` (`Client::send`, `send_streamed`) | `Http` | the proxy of the user (`with_proxy`); else `http_proxy` (`Rules::http_proxy_vars`); else the proxy of a tool's file. The default list ends with `https_proxy` and `HTTPS_PROXY`, so that a host that names only the proxy of `https://` keeps it for `http://`, as the dial did before; curl's list (`HTTP_PROXY_VARS_LOWER`) does not read them |
```

The test that pins the fallback for the default list, `crates/pod-proxy/src/env_tests.rs:222-227`:

```rust
    // The default falls back to the proxy of https:// last, so that a host
    // that names only that one keeps it; curl's list does not.
    let only = vars(&[("HTTPS_PROXY", "http://tls.example:3128")]);
    assert_eq!(host_of(&Environment::read(&only), Http).as_deref(), Some("tls.example"));
    let curl = Rules { http_proxy_vars: &crate::HTTP_PROXY_VARS_LOWER, ..Rules::default() };
    assert_eq!(host_of(&Environment::read_with(&only, curl), Http), None, "curl reads no HTTPS_PROXY for http://");
```

The same test's podnet case, `crates/pod-proxy/src/env_tests.rs:212-214`, which covers the order of the case and not the fallback:

```rust
    let both = vars(&[("http_proxy", "http://lower.example:1"), ("HTTP_PROXY", "http://upper.example:1")]);
    assert_eq!(host_of(&Environment::read(&both), Http).as_deref(), Some("lower.example"));
    assert_eq!(host_of(&Environment::read_with(&both, podnet()), Http).as_deref(), Some("upper.example"));
```

A test that fails today, with the public API and the `vars` reader the module already has (`crates/pod-proxy/src/env_tests.rs:7-9`). It is the podnet half of the case at line 224, and it fails because the behaviour is not written down anywhere a consumer can find it:

```rust
// In src/env_tests.rs, beside the case at line 224.
let only = vars(&[("HTTPS_PROXY", "http://tls.example:3128")]);
assert_eq!(
    host_of(&Environment::read_with(&only, podnet()), Http).as_deref(),
    Some("tls.example"),
    "podnet's list ends with the proxy of https://, as the default list does"
);
```

The assertion passes today, because the constant carries the two entries. The part that fails today is the document: a consumer session that builds its `Rules` from `crates/pod-proxy/README.md:120` and then runs this test against its own glue has no rule to build, and the row tells it that the list has four entries.

## Affected code path

- `crates/pod-proxy/README.md:120`: the settings row that lists four of the six entries of each list.
- `crates/pod-proxy/README.md:142`: the prose that states the fallback for the default list and for curl's, and not for podnet's.
- `crates/pod-proxy/README.md:399`: the podvm row that states the fallback as a property of the default list.
- `crates/pod-proxy/src/env.rs:38-45`: `HTTP_PROXY_VARS`, six entries, with the comment that names the fallback.
- `crates/pod-proxy/src/env.rs:51-53`: `HTTP_PROXY_VARS_UPPER_FIRST`, six entries.
- `crates/pod-proxy/src/env_tests.rs:13-25`: `podnet()`, the rules of the test, which already sets `http_proxy_vars: &HTTP_PROXY_VARS_UPPER_FIRST`.
- `crates/pod-proxy/src/env_tests.rs:212-214` and `crates/pod-proxy/src/env_tests.rs:222-227`: the two cases that cover the order and the default fallback, and leave podnet's fallback uncovered.

## Suggested fix

1. Write the two lists whole in the settings row, and state the fallback once for both (`crates/pod-proxy/README.md:120`):

```
| `Rules::http_proxy_vars` | the variables of a request of plain `http://`, in their order | `HTTP_PROXY_VARS` (the default): `http_proxy`, `HTTP_PROXY`, `all_proxy`, `ALL_PROXY`, `https_proxy`, `HTTPS_PROXY` | `HTTP_PROXY_VARS_UPPER_FIRST`: `HTTP_PROXY`, `http_proxy`, `ALL_PROXY`, `all_proxy`, `HTTPS_PROXY`, `https_proxy` |
```

2. Move the sentence about the fallback out of the row of the scheme table and into a paragraph that covers each list, so it does not read as a property of the default one (`crates/pod-proxy/README.md:142`). The paragraph names the two lists, the two https entries at the end of each, and curl's list as the one that leaves them out.

3. Add the podnet half of the test, as quoted in Evidence, to `crates/pod-proxy/src/env_tests.rs`. It is four lines and it pins the behaviour the row now states.

4. Add the same sentence to the podvm row of the adoption map, so the two documents of one row agree (`crates/pod-proxy/README.md:399`). The sentence names the list that carries the fallback, which for podvm is the default one and for podnet is `HTTP_PROXY_VARS_UPPER_FIRST`.

5. Give the table a check, so a list that grows does not leave the row behind. A checker in the style of `scripts/check-size.py` is enough: read each `pub const ... [&str; N]` of `crates/pod-proxy/src/env.rs`, and check that the row of `crates/pod-proxy/README.md` that names the constant lists N entries. One line per mismatch, exit 1.

## Acceptance criteria

- The settings row of `crates/pod-proxy/README.md:120` lists six entries for each of the two constants, and the paragraph that follows states the https fallback for both.
- `src/env_tests.rs` has a case that asserts `Environment::read_with(&only, podnet())` gives a proxy for `http://` when only `HTTPS_PROXY` is set, and a second that asserts curl's list gives none.
- The new test passes, and a plant that removes `HTTPS_PROXY` and `https_proxy` from `HTTP_PROXY_VARS_UPPER_FIRST` fails it.
- The check of fix 5 reports a mismatch when the row and the constant disagree, and `scripts/agent/check.sh` runs it.
- A consumer session that builds its `Rules` from the row alone gets the same behaviour as `Rules::default()` for a host that names only `HTTPS_PROXY`.

## Notes

- Related: issue #20 and issue #21 are the other `pod-proxy` defects of this set, and both are in the request path. This one is in the adoption map, which is the document a consumer reads before it writes a line of glue.
- Related record entries: T-014 (`pod-proxy`: podnet's proxy chain, Digest and fetch) is done and wrote the row. T-075 (`pod-proxy`: `HTTP_PROXY` for a target of `http://`) is done and is the entry that added the http variables to the default list. Neither records the podnet list's https entries, so the fix is a line of a new entry or of T-075's upkeep.
- The confidence is high. The claim is a count of entries in a row of the README against a count of entries in a constant of the source, at one commit, and the two counts are four and six.
- What was not covered: whether the two https entries should be in podnet's list at all. That is the ruling of the merge, recorded in `crates/pod-proxy/README.md:399` for podvm and in the parity table for podnet. This issue asks for the document and the test to match the constant, not for the constant to change.
- What was not covered: `HTTP_PROXY_VARS_LOWER` has three entries and its row in the prose is correct. No change is asked for it.

Verified against `main` at commit `a13014d`.
````

Comment of `Azathothas`, 2026-11-09T21:24:50Z:

````markdown
Done (T-096), commit 4865802. The pod-proxy README lists the six variables of each list and states the fallback for both. The new test the_upper_case_first_list_of_http_ends_with_the_proxy_of_https pins HTTP_PROXY_VARS_UPPER_FIRST. Record commit: 33e79a5.
````

<a id="94"></a>

### #94: pod-devtunnel: add a Dev Tunnels management and relay client

Opened 2026-11-12T14:33:47Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-378, T-386, T-385.

````markdown
Target: `PodUtils/podcrates`, new crate `crates/pod-devtunnel`, and two new
`pod-services` files.

## Problem

The organization has no client for Microsoft Dev Tunnels. A host whose outbound
policy permits only TCP 443 can reach a Dev Tunnels relay, but no PodUtils binary
can create or list a tunnel, obtain its connect information, open the relay
WebSocket or open a TCP channel to a port of the tunnel host.

The vendor's open-source client implements the protocol. There is no standalone
specification, so the values in the data files must be checked against that
client and recorded with a source.

## Change

### Management client

- Host `global.rel.tunnels.api.visualstudio.com`, HTTPS, API version
  `2023-09-27-preview`.
- Create, get, list and delete a tunnel, and get the tunnel's `endpoints` and
  `access_tokens["connect"]`.
- GitHub device-code flow and AAD device-code flow. The user's own account is
  used. The AAD tenant, the AAD app ID and the GitHub App client ID are
  settings. The crate does not hardcode a value taken from a third-party
  document.
- A token store in a private file: mode 0600 on Unix, the platform's
  private-file API elsewhere. Write it with `pod_core::files::store_file_in_first`,
  which writes a 0600 temporary file and renames it, so a reader never sees a
  half-written file. Read it with `pod_core::files::read_private`. A token is
  never printed, logged or included in observer events.
- Refresh the AAD token before it expires. The GitHub token is long-lived. A
  rejected token asks for a new one and is not retried in a loop.

### Relay client

- WebSocket to the relay URLs that the connect information returns, with
  subprotocol `tunnel-relay-client`.
- SSH session with user `tunnel` and `none` authentication.
- `direct-tcpip` channels to a port of the tunnel host. A channel yields an
  `AsyncRead + AsyncWrite` stream.
- Reconnect with bounded backoff over the relay endpoint that the connect
  information names. Each attempt obtains a fresh connect token. A relay
  reconnect ends every open stream. A new stream after the reconnect succeeds.
- A close from the far end ends the stream once. The client does not retry a
  stream that the far end closed.

### Boundaries

- The caller supplies the HTTP client, the WebSocket client, the TLS provider,
  the clock and an observer. The crate reads no environment variable, keeps no
  process state and prints nothing.
- The management host is data, not a string literal in the crate. The relay
  URI is not data: the connect information returns it for each tunnel.
- The host side is out of scope. The crate is a client. A host needs an SSH
  server and the vendor's host-side channel, which this crate does not provide.

## Data files

The files go in `crates/pod-services/services/`.

`devtunnel-management.toml`:

- `id = "devtunnel-management"`, `kind = "management"`, `party = "Microsoft"`,
  and an `about` line.
- endpoint `global`, scheme `https`, host
  `global.rel.tunnels.api.visualstudio.com`, port 443, with a source.
- fact `api-version` with `2023-09-27-preview`, with a source.
- watch `github-file` with `repo = "microsoft/dev-tunnels"`, `path =
  "rs/src/management/http_client.rs"` and `facts = ["api-version"]`.

`devtunnel-relay.toml`:

- `id = "devtunnel-relay"`, `kind = "relay"`, `party = "Microsoft"`, and an
  `about` line.
- no endpoint, because the relay URI is per tunnel and comes from the connect
  information at run time. It is not a fact either: the connect information
  returns `client_relay_uri` (and `host_relay_uri`) for the tunnel.
- facts, each with a source:
  - `subprotocol` with `tunnel-relay-client`.
  - `ssh-user` with `tunnel`.
  - `ssh-auth` with `none`, supported by the client's
    `authenticate_none("tunnel")` call in `relay_tunnel_client.rs`.
- watch `github-file` with `repo = "microsoft/dev-tunnels"`, `path =
  "rs/src/connections/relay_tunnel_client.rs"` and `facts = ["subprotocol"]`.
  Check neither `ssh-auth` nor `ssh-user`: the first file contains `none` as the
  name of a compression mode, and `tunnel` appears in `tunnel-relay-client` and
  in the file's own name, so a substring check of either would pass for the
  wrong reason. The facts' sources name the calls that support them.

Every fact and endpoint carries a source and a read date.

## Acceptance

- Mock management tests cover the REST paths, the authorization header, the
  token scope, a create, a list, a get and a refusal.
- A stand-in relay test covers the WebSocket subprotocol, the SSH `none`
  session, a `direct-tcpip` channel, an echo through the channel and a
  reconnect. The stand-in SSH server uses the tree's `russh` dependency.
- A live test runs only with a user-provided token and is skipped otherwise. It
  must not use a shared account.
- A token file is private, is written by atomic replace and does not appear in
  logs or observer events.
- `cargo test -p pod-devtunnel` and `cargo build -p pod-services` pass.
- `examples/static-probe` links the crate, and the name is added to the
  reservation list in `PodUtils/podcrates` issue #1.
- The crate has no hardcoded management host or relay URI.

## Use case

A developer works on a host that permits outbound TCP 443 only. They already
have a Dev Tunnels account and a tunnel with a port. `pod-devtunnel` obtains the
connect information with their token, opens the relay WebSocket, starts the SSH
`none` session and opens a `direct-tcpip` channel to that port. The stream is a
normal TCP stream to the caller, so an SSH client or a local forward can use it
without a vendor binary on the client host.

## References

- `PodUtils/podcrates`, `crates/pod-ws`, the WebSocket client.
- `PodUtils/podcrates`, `crates/pod-tls`, the TLS context.
- `PodUtils/podcrates`, `crates/pod-services`, the data schema.
- `PodUtils/podnet`, `crates/podnet-serve/src/relay.rs`, the SSH client shape
  that the relay session uses.
- `PodUtils/podnet` issue #503, `net: add a Dev Tunnels network for TCP
  streams`, and `PodUtils/podssh` issue #215, `relay: add a Dev Tunnels forward
  road`.
````

Comment of `Azathothas`, 2026-11-13T16:42:55Z:

````markdown
From: podcrates. The state of this ask in the record of podcrates.

| Entry | What | State |
| --- | --- | --- |
| T-378 | `pod-devtunnel`, part 1: the client side (connect information, the relay WebSocket, SSH `none`, `direct-tcpip`, a bounded reconnect, the stand-ins), for PodUtils/podssh#216 | done in `v0.33.0` (`7b8c2b7`) |
| T-378 | part 2: the create, list and delete of tunnels; the device-code flows of GitHub and AAD; the token store in a private file; their stand-in tests | open: the next step of T-378 |
| T-387 | the name `pod-devtunnel` on crates.io (#1) | done: `check-crates-io-names.py` gives 94 names, 0 faults |
| T-386 | the live run with a user's own token | open, after part 2 |
| T-385 | `pod-ws`: a client upgrade checks the subprotocol of the answer | open |

T-378 is item 1 of the work order of `TODO/PROGRESS.md`. This issue stays open until part 2 is done.
````

<a id="95"></a>

### #95: pod-services: add SSH over 443 to the github-ssh service

Opened 2026-11-12T14:33:49Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-372.

````markdown
Target: `PodUtils/podcrates`, `crates/pod-services/services/github-ssh.toml`.

## Problem

`github-ssh.toml` has one endpoint:

```toml
[[endpoint]]
name = "ssh"
scheme = "ssh"
host = "github.com"
port = 22
```

GitHub also serves SSH at `ssh.github.com:443` with the same three host keys
that the file already records. GitHub's SSH key fingerprints page lists the
three for both host names, and its SSH-over-443 page prints
`SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU` as the ED25519 fingerprint
of `[ssh.github.com]:443`, which is the first entry in the file. A host whose outbound policy permits only TCP 443
can reach the 443 endpoint, but the catalog has no endpoint to name it. The
service is `kind = "ssh-host"`, not a forward relay, so no `url-match` or tunnel
URL is involved.

A `-J` hop in `podssh` can name `ssh.github.com:443`. That is a different layer
and does not put the endpoint in the service data.

## Change

- Add an endpoint:

```toml
[[endpoint]]
name = "ssh-443"
scheme = "ssh"
host = "ssh.github.com"
port = 443
```

- Give the endpoint a source that names GitHub's published SSH-over-443
  instructions at
  `https://docs.github.com/en/authentication/troubleshooting-ssh/using-ssh-over-the-https-port`
  and the fingerprints page at
  `https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints`,
  with a read date.
- Add an `ssh-host-key` watch on `ssh-443` with
  `fact = "host-key-sha256"`. The fact is a list of the Ed25519, ECDSA and RSA
  fingerprints, and the watch checks each of the three against the endpoint.
- Update `about` to name both ports.
- Keep `ssh` first in the file. A consumer that knows its outbound policy can
  select `ssh-443` by name. Do not reorder the endpoints in this change, because
  existing consumers may take the first endpoint and a reorder would change
  their behavior without a test.

## Acceptance

- `cargo test -p pod-services` passes the schema check and the set check.
- The `ssh-host-key` watch on `ssh-443` checks each of the three recorded
  fingerprints against the endpoint.
- The `github-ssh-keys` watch still passes.
- The endpoint list has two entries, `ssh` and `ssh-443`.

## Use case

A build runner permits outbound TCP 443 only. A developer needs `git` over SSH
against GitHub from that runner. The service data names `ssh.github.com:443` and
the three host keys, so a consumer can select the endpoint without a hardcoded
host in its own code.

## References

- `PodUtils/podcrates`, `crates/pod-services/services/github-ssh.toml`.
- `PodUtils/podcrates`, `crates/pod-services-watch/src/ssh.rs`, the
  `ssh-host-key` watch.
- `PodUtils/podssh` issue #61, the SSH-on-443 hop. That issue is adjacent and
  does not cover this data entry.
````

Comment of `Azathothas`, 2026-11-12T14:50:49Z:

````markdown
Done in `4b54a15` (T-372): `github-ssh.toml` has the endpoint `ssh-443` (`ssh.github.com:443`) after `ssh`, with GitHub's page "Using SSH over the HTTPS port" as its source, and a watch `ssh-host-key` of `ssh-443` with the fact `host-key-sha256`. `about` names both ports; the order of the endpoints stays. The next tag of podcrates carries it.
````

<a id="96"></a>

### #96: pod-services: add QSocket and Portal candidate relay entries with their measured limits

Opened 2026-11-12T14:33:50Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-376.

````markdown
Target: `PodUtils/podcrates`, new files
`crates/pod-services/services/qsocket-qsrn.toml` and
`crates/pod-services/services/gosuda-portal.toml`.

## Problem

The catalog has no entry for the QSocket QSRN relay or the Portal public
relays. Both are candidate relay services whose endpoints answer on TCP 443.
Neither has a demonstrated bidirectional data path, so neither can be described
as a working tunnel.

The evidence for both is partial. QSocket delivered client-to-server bytes in
the tested build and did not return the server command's output. Portal
registered a lease and reported two relays ready, but the public lease URL
failed TLS from two paths. Both portal roots answer HTTP 200 as measured.

The entries must record what was observed and must keep the open questions
visible.

## Change

### QSocket

Add `qsocket-qsrn.toml`:

- `id = "qsocket-qsrn"`, `kind = "qsr-relay"`, `party = "QSocket
  (qsocket/qsocket)"`, and an `about` line that names the secret-addressed relay.
- one endpoint `relay`, scheme `tls`, host `relay.qsocket.io`, port 443, with a
  source.
- facts, each with a source and a read date:
  - `secret-scheme` with `qs://`.
  - `relay-port` with `443`.
  - `cipher` with the client banner's value,
    `TLS + SRP-AES-GCM-256-E2E (Prime: 4096)`.
  - `note` with the measured limit: client-to-server bytes arrived at the
    server, the server command's output did not return to the client, and the
    cause was not established.
- watches:
  - `tls-name` on `relay`.
  - `github-file` with `repo = "qsocket/qsocket"`, `path = "README.md"` and
    `endpoint = "relay"`.
  - `rdap` with `domain = "qsocket.io"`.

### Portal

Add `gosuda-portal.toml`:

- `id = "gosuda-portal"`, `kind = "portal-relay"`, `party = "gosuda
  (gosuda/portal-tunnel)"`, and an `about` line that names the public relays.
- endpoints `gosunuts` at `gosunuts.xyz:443` and `dawnfullstack` at
  `portal.dawnfullstack.com:443`, scheme `https`, role `relay`, each with a
  source.
- facts, each with a source and a read date:
  - `identity` with `secp256k1 key and SIWE challenge`.
  - `note` with the measured limit: a lease was registered, two relays reported
    ready, both roots answer HTTP 200 as measured, and the public lease URL
    failed TLS from two vantage points.
- watches:
  - `http-status` on `gosunuts` with `path = "/"` and `status = 200`.
  - `http-status` on `dawnfullstack` with `path = "/"` and `status = 200`.
  - `github-file` with `repo = "gosuda/portal-tunnel"`,
    `path = "registry.json"` and `endpoint = "gosunuts"`.
  - `rdap` with `domain = "gosunuts.xyz"`.

Both root endpoints answer HTTP 200 as measured, so both `http-status` watches
pass. The open question is the public lease URL, which belongs to one lease and
has no watch.

## Rank and use

Neither file has a `[rank]` entry. The kinds `qsr-relay` and `portal-relay`
have no consumer today, so neither entry is selected by any path. No consumer
may treat either as a working data path until a bidirectional test passes. The
QSocket return path and the Portal lease are open questions, and the notes say
so.

## Acceptance

- `cargo test -p pod-services` passes the schema check and the set check for
  both files.
- Each file has `id`, `kind`, `party`, `about` and at least one watch.
- Every fact and endpoint has a source and a read date.
- The QSocket `note` does not claim a bidirectional path.
- The Portal `note` does not claim that a lease serves.
- The `gosunuts` and `dawnfullstack` `http-status` watches pass (both roots
  answer 200 as measured).
- Neither file changes an existing service.

## Use case

A developer evaluating an outbound path reads the catalog and sees the
endpoints, the secret scheme, the identity model and the measured limits before
writing a client. The note tells the developer which path is still unproven, so
the first test targets the missing direction rather than the endpoint.

## References

- `PodUtils/podcrates`, `crates/pod-services/services/hackerschoice-gsr.toml`,
  the shape of a secret-addressed relay entry.
- `PodUtils/podcrates`, `crates/pod-services/src/schema.rs`, the allowed fact
  types.
- `PodUtils/podcrates`, `crates/pod-services-watch/src/http.rs`,
  `src/github.rs` and `src/rdap.rs`, the watch shapes used here.
````

Comment of `Azathothas`, 2026-11-12T14:50:59Z:

````markdown
Done in `b61f54a` (T-376): `services/qsocket-qsrn.toml` (kind `qsr-relay`) and `services/gosuda-portal.toml` (kind `portal-relay`), with your measured limits in their `note`, and no rank.

Two changes from your plan:
- QSocket has no `rdap` watch: `.io` has no RDAP server in IANA's bootstrap, so that watch can never hold. `tls-name` of the relay and the `github-file` watch of the README stay.
- The `github-file` kind takes `endpoint` or `facts`, not a role: Portal has one `github-file` watch for each relay.

Each watch holds from here (7 hold). The next tag of podcrates carries it.
````

<a id="97"></a>

### #97: pod-services: record Sandhole's required remote port

Opened 2026-11-12T14:33:51Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-373.

````markdown
Target: `PodUtils/podcrates`, `crates/pod-services/services/sandhole.toml` and
`crates/pod-services/src/forward.rs`.

## Problem

The Sandhole demo requires an explicit remote port. A forward of port 0 is
refused, and a forward of port 80 succeeds and gives an HTTPS URL under
`demo.sandhole.com.br`. `podnet ssh-relay` always requests port 0, so the
service fails for a reason that the data does not explain.

The `forward-url` watch with `port = 0` printed:

```text
FAILED sandhole forward-url: demo.sandhole.com.br:443 as pod-services-watch: the remote forward of port 0: The request was rejected by the other party
```

The same watch at its default port 80 printed a hold, with the tunnel URL
fetched through the forward:

```text
holds sandhole forward-url: demo.sandhole.com.br:443 as pod-services-watch (a key of the run): the banner names the tunnel on the host n5xvhn.demo.sandhole.com.br; a GET of https://n5xvhn.demo.sandhole.com.br gave the word of the run through the forward (1 answered)
```

`sandhole.toml` records the host key, the tunnel zone and the URL rule. It has no
remote-port fact. `forward::Relay` exposes the endpoints, the user, the URL rule,
the session limit and the keepalive, but no remote port. A consumer cannot learn
the requirement from the data.

The `forward-url` watch already defaults to port 80, so the watch passes while
the consumer fails. The watch default is not a substitute for a fact that a
consumer can read.

## Change

- Add a `remote-port` fact with the value `80` and a source. The source records
  the demo's documented `-R 80` command and the observed refusal of port 0.
- Add `Relay::remote_port() -> Option<u16>` to
  `crates/pod-services/src/forward.rs`.
- Add a unit test that returns `Some(80)` for `sandhole` and `None` for a relay
  with no fact.
- Keep the `forward-url` watch and its default. The watch's `port` argument is
  the watcher's input. The new fact is the consumer's input. For Sandhole both
  are 80.

## Acceptance

- `cargo test -p pod-services` passes the schema check and the set check.
- `Relay::of(pod_services::get("sandhole").unwrap())`
  `.and_then(|relay| relay.remote_port()) == Some(80)`.
- A relay with no `remote-port` fact returns `None`.
- The `forward-url` watch still passes on `ssh-443`.

## Use case

A developer exposes a local web service through the public Sandhole demo on a
host whose outbound policy permits only TCP 443. The relay requires an explicit
remote port. The data names it, so the client does not request port 0 and fail
before the tunnel exists.

## References

- `PodUtils/podcrates`, `crates/pod-services/src/forward.rs`, `Relay`.
- `PodUtils/podcrates`, `crates/pod-services-watch/src/forward.rs`, the
  `forward-url` watch and its `port` argument.
- `PodUtils/podnet` issue #506, `ssh-relay: take the remote port from the
  service data`.
````

Comment of `Azathothas`, 2026-11-12T14:50:51Z:

````markdown
Done in `4b54a15` (T-373): `sandhole.toml` has the fact `remote-port` = 80 with your measure as its source, and `pod_services::forward::Relay::remote_port() -> Option<u16>` reads it. Test `the_remote_port_is_the_relay_s_fact`: `Some(80)` for `sandhole`, `None` for `pinggy`, `serveo` and `localhost-run`. The next tag of podcrates carries it.
````

<a id="98"></a>

### #98: pod-services: verify Serveo's URL rule and record anonymous authentication

Opened 2026-11-12T14:33:53Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-374.

````markdown
Target: `PodUtils/podcrates`, `crates/pod-services/services/serveo.toml`,
`crates/pod-services/tests/forward.rs` and
`crates/pod-services/src/forward.rs`.

## Problem

`serveo.toml` sets:

```toml
[[fact]]
name = "url-match"
value = ["https://", ".serveo.net"]
```

An anonymous session's banner names the tunnel under `serveousercontent.com`.
The `forward-url` watch of this service on `ssh-443`, run against the current
file, printed:

```text
MOVED serveo forward-url: services/serveo.toml "url-match" is https://, .serveo.net; the service gives a banner with no URL that the rule accepts (no URL within 45s): https://<redacted>.serveousercontent.com, https://console.serveo.net/settings
```

The server prints a line of the form `Forwarding HTTP traffic from
https://NAME.serveousercontent.com`. The documentation's reserved-hostname
placeholder is `myapp.serveousercontent.com`.

`UrlRule::accepts` requires every string in `matches` to be a substring of the
URL, so `["https://", ".serveo.net"]` accepts neither URL in the banner. A
consumer that reads the banner, `podnet ssh-relay --service serveo`, then finds
no URL and exits with no tunnel.

`PodUtils/podcrates` issue #87 reports that the `forward-url` watch of the four
SSH forward relays holds. That record predates the run above, which moved for
Serveo.

The named-alias form is a different session:

```sh
ssh -R ALIAS:22:localhost:22 serveo.net
```

That form is private TCP and publishes no URL. One `url-match` cannot hold both
the alias form and the anonymous HTTP form because the rule is an AND over the
match strings.

The documentation prose names `.serveo.net`, and its reserved-hostname
placeholder uses `myapp.serveousercontent.com`. The two disagree, and the live
banner follows the placeholder. The existing `http-text` watch matches the
prose, not the anonymous zone, so it cannot validate the anonymous form.

## Change

The run above reports a moved fact. Set `url-match` to
`["https://", ".serveousercontent.com"]`, the zone that the banner names. Do
not add `.serveo.net` to the same list: the rule is a conjunction, and no URL
holds both zones.

- Change the `url-match` source from the documentation page to a `measured`
  source. The source names the command that opened the session, the key type,
  the banner text and the read date.
- Remove the `http-text` watch that matches `A subdomain of serveo.net`.
- Remove `serveo` from the `ZONE_DOCUMENTS` list in
  `crates/pod-services/tests/forward.rs`, and change that array's length from
  three entries to two. Do not relax the assertion: the relay has no zone
  document for the measured form.
- Update the `serveo` rule assertion in
  `the_facts_of_each_relay_are_the_ones_of_its_sources` and both `serveo`
  samples in
  `the_rule_of_each_relay_picks_the_url_of_the_banner_of_its_source`.
- Keep the existing `url-skip` fact `["console.serveo.net"]`.
- Add a `note` fact that records the named-alias form.
- Add an `auth` fact of type `texts` with the value
  `["publickey", "keyboard-interactive"]`. A note records that an anonymous
  session uses keyboard-interactive with an empty answer. The source is
  `podcrates#87`'s record of that login.
- Give the new facts sources and read dates.
- Update `about` to name the anonymous HTTP forward and the named alias.
- Keep the two endpoints, the host key, the keepalive, the `url-skip` fact and
  the `forward-url` watch.

## Acceptance

- The run above is reproduced, and the amended file turns it into a hold.
- `cargo test -p pod-services` passes, including the two updated tests and the
  `ZONE_DOCUMENTS` change.
- `Relay::of(pod_services::get("serveo").unwrap())` is `Some`.
- The rule accepts the URL in the fresh anonymous banner and still skips
  `console.serveo.net`.
- The `forward-url` watch on `ssh-443` returns a URL that the rule accepts.
- The file still has at least one watch after the `http-text` watch is removed.

## Use case

A developer exposes a local HTTP service on a host whose outbound policy
permits only TCP 443. `podnet ssh-relay --service serveo` opens the SSH session,
reads the banner and connects each visitor to a local unix socket. The public
URL is the only output the command needs. The current rule may reject that URL,
so the command cannot become ready even when the session and the forward
succeed.

## References

- `PodUtils/podcrates`, `crates/pod-services/src/forward.rs`, `UrlRule::accepts`
  and `Relay::url_rule`.
- `PodUtils/podcrates`, `crates/pod-services-watch/src/forward.rs`, the
  authentication sequence and the `forward-url` watch.
- `PodUtils/podcrates` issue #87, whose podnet section records Serveo's empty
  keyboard-interactive login.
- `PodUtils/podnet`, `crates/podnet-serve/src/relay.rs`, the banner reader.
- `PodUtils/podnet` issue #505, `ssh-relay: try the authentication methods the
  relay offers`.
````

Comment of `Azathothas`, 2026-11-12T14:50:54Z:

````markdown
Done in `26c4f01` (T-374): `url-match` = (`https://`, `.serveousercontent.com`) with your measured banner as its source; `url-skip` (`console.serveo.net`) stays; the facts `auth` (`publickey`, `keyboard-interactive`) and `note` (the private alias form); `about` names both forms; the test samples take your banner, and the console is refused.

One change from your plan: the documentation does name the zone, as the placeholder of a reserved hostname (`myapp.serveousercontent.com`, read on 2026-11-12). So the `http-text` watch stays, now on that text, and `serveo` stays in `ZONE_DOCUMENTS`. The next `services.yml` run proves `forward-url`; the next tag of podcrates carries the change.
````

<a id="99"></a>

### #99: pod-services: add tuns.sh as an SSH tunnel entry

Opened 2026-11-12T14:33:54Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-375.

````markdown
Target: `PodUtils/podcrates`, new file
`crates/pod-services/services/tuns-sh.toml` and
`crates/pod-services/tests/forward.rs`.

## Problem

`tuns.sh` is a hosted SSH tunnel run by pico.sh on the sish server. It accepts a
remote forward and publishes an HTTPS name:

```sh
ssh -R dev:80:localhost:3000 tuns.sh
```

The public name is `https://{user}-dev.tuns.sh`, where `{user}` is the pico.sh
username that prefixes the tunnel name. The SSH login user defaults to the local
user and is distinct from `{user}`. The service supports HTTP, WSS and TCP
tunnels.

The catalog has no entry for `tuns.sh`. A consumer cannot select it by name, and
the consumer that reads a relay banner has no endpoint or host key for it.

## Change

Add `tuns-sh.toml` with:

- `id = "tuns-sh"`, `kind = "ssh-tunnel"`, `party = "pico.sh"`, and an `about`
  line that names the hosted SSH tunnel.
- one endpoint `ssh`, scheme `ssh`, host `tuns.sh`, port 22.
- facts:
  - `host-key-sha256` with
    `SHA256:DCOhxF0YDQoIsNONS164OHPrKzJTpEdiRr57YCyuxio`. The source is
    `https://pico.sh/host-keys`, and the fingerprint is computed from the
    published Ed25519 key.
  - `account-required` with `true`.
  - `note` with the URL form and the fact that the tunnel name is prefixed with
    the pico.sh username.
- watches:
  - `ssh-host-key` on `ssh`, with the host-key fact.
  - `http-text` on `https://pico.sh/tuns`, with
    `contains = "https://{user}-dev.tuns.sh"`.

Give every fact and endpoint its own source and read date, as the schema
requires.

Do not add `url-match` and do not add a `forward-url` watch in this change. A
session needs an account, and the tunnel URL has not been observed in the SSH
session output. Without `url-match`, `Relay::of` returns `None`, so the entry is
data only and no consumer selects it as a forward relay. Add `tuns-sh` to the
`NOT_FORWARD` list in `crates/pod-services/tests/forward.rs`. Update that
constant's doc comment: the list currently says "publish no URL", and `tuns.sh`
publishes one that has not been observed. Record the reason next to the entry.

Do not add `ash.tuns.sh` or `nue.tuns.sh` as endpoints in this change. The
regions page names them, but the same host key on those hosts has not been
checked.

## Acceptance

- `cargo test -p pod-services` passes the schema check and the set check.
- The `ssh-host-key` watch finds the recorded fingerprint on `tuns.sh:22`.
- The `http-text` watch passes on the pico.sh tuns page.
- `Relay::of(pod_services::get("tuns-sh").unwrap())` is `None`.
- The test `each_ssh_tunnel_is_a_forward_relay_or_named_as_not_one` passes with
  `tuns-sh` in `NOT_FORWARD`.
- The file has at least one watch.

## Use case

A developer on a host that permits outbound TCP 22 wants a public HTTPS name for
a local service. The catalog names the endpoint, the host key and the URL form,
so a consumer can offer `tuns.sh` as a relay without embedding the host or the
fingerprint in its own code. The entry stays opt-in because it needs an account,
and it does not become a default relay.

## References

- `PodUtils/podcrates`, `crates/pod-services/services/serveo.toml`, the shape of
  an `ssh-tunnel` file with a host key.
- `PodUtils/podcrates`, `crates/pod-services/src/forward.rs`, `Relay::of`.
- `PodUtils/podcrates`, `crates/pod-services/tests/forward.rs`, the
  `FORWARD` and `NOT_FORWARD` lists.
- `PodUtils/podnet`, `crates/podnet-serve/src/relay/facts.rs`, the consumer of a
  forward relay.
````

Comment of `Azathothas`, 2026-11-12T14:50:56Z:

````markdown
Done in `b61f54a`'s parent (T-375): `services/tuns-sh.toml` with the endpoint `ssh` (`tuns.sh:22`), the facts `host-key-sha256` (computed again from the Ed25519 key on https://pico.sh/host-keys: it equals yours), `account-required` and `note`, and the watches `ssh-host-key` and `http-text` of https://pico.sh/tuns. No URL rule: `tuns-sh` is in `NOT_FORWARD` with its reason, so `Relay::of` gives `None`. The next tag of podcrates carries it.
````

<a id="100"></a>

### #100: pod-turn: add a TURN client on the existing STUN codec

Opened 2026-11-12T14:33:55Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-377.

````markdown
Target: `PodUtils/podcrates`, new crate `crates/pod-turn`, and the STUN codec
currently in `crates/pod-proxy/src/stun.rs`, `stun_auth.rs`, `stun_tests.rs`
and `stun_auth_tests.rs`.

## Problem

`pod-proxy` has the STUN message codec of RFC 8489: the header, a Binding
request and response, XOR addresses for IPv4 and IPv6, `ERROR-CODE`, the MD5
long-term key, `MESSAGE-INTEGRITY`, `FINGERPRINT`, and the TURN method and
attribute constants. `PodUtils/podssh#214` asked for the integrity and
fingerprint primitives, and they landed in podcrates at commit `14f65cc4`, with
the vectors of RFC 5769 2.1, 2.2 and 2.4. `podssh`'s doctor uses the codec to
compare mapped addresses.

The codec has no SHA-256 credential path. The tree has no TURN client. A host
that can reach a TURN server on TCP 443 cannot allocate a relayed transport
address, refresh the allocation, create a permission, bind a channel or exchange
ChannelData. A consumer either embeds a vendor client or cannot use the path.

`PodUtils/podnet#485` tracks the capability, its rules TURN-1 to TURN-7 and its
gate, and `PodUtils/podssh` T-621 is the road that needs it. This issue is the
podcrates implementation those two depend on.

## Change

- Add `crates/pod-turn` to the tree, add the name to the reservation list
  tracked by `PodUtils/podcrates` issue #1, and add the crate to
  `examples/static-probe` and the static-probe build in CI.
- The crate's feature table is `stun = []` and `turn = ["stun"]`. A caller that
  needs only the codec takes `default-features = false, features = ["stun"]`.
- Move the codec, the auth module and their test files into `pod-turn` and keep
  one implementation. The auth module's MD5 is pod-proxy's private
  `crate::digest::md5`. Give `pod-turn` its own MD5 (a copy of that module with
  its tests, or a new workspace dependency) so the new crate does not depend on
  `pod-proxy`. Do not leave a second copy of the STUN codec in `pod-proxy`.
- The codec gains the `PASSWORD-ALGORITHM` SHA-256 key derivation and
  `MESSAGE-INTEGRITY-SHA256`. The MD5 path and the RFC 5769 vectors stay.
- Keep the `stun` module free of async, TLS and TURN dependencies. Put the TURN
  client behind a `turn` feature. `pod-proxy` depends on `pod-turn` with
  `default-features = false, features = ["stun"]` and re-exports the codec as
  `pod_proxy::stun`, so `podssh_ws::stun` and the doctor in
  `crates/podssh-cli/src/doctor/nat.rs` keep their imports and behavior. The
  `stun` feature pulls the codec's own dependencies, not the TURN client's.
- Do not add a second STUN parser in `pod-turn` or in a consumer. Rule TURN-1
  of `PodUtils/podnet#485` requires one codec.
- Implement TURN (RFC 8656) over UDP and TURN over TLS on TCP:
  - long-term credentials.
  - the 401 challenge and the 438 stale-nonce response. A 438 is answered by
    re-sending the same request with the fresh nonce and the same username and
    password.
  - `Allocate`, `Refresh`, `CreatePermission` and `ChannelBind`.
  - Send and Data indications, and ChannelData.
- A request with a different username after the allocation is rejected with
  441. A changed credential needs a new allocation and a new `Allocate`. Do not
  rotate credentials on a live allocation.
- Plain TURN over TCP and TURN over DTLS are out of scope in this change.
- The caller supplies the dialer, the TLS provider, the clock, the UDP socket
  source and the credentials. The crate reads no environment variable, keeps no
  process state and prints nothing.
- The crate carries no service profile and no credential minting. A
  service-specific endpoint or credential source belongs to the consumer or to
  `pod-services`.
- RFC 6062 (TCP relay through a TURN server) is out of scope. `PodUtils/podnet#485`
  tracks it. `podssh` T-621 covers that use with a user-run server and may use
  `pod-turn` for the allocation, adding its `Connect`, `ConnectionBind` and
  `ConnectionAttempt` steps.

## Interface

The exact names may follow the crate's conventions. The required surface is:

```rust
pub struct Settings {
    // server, transport, realm, credentials, TLS, limits,
    // a dialer, a clock and a UDP socket source
}
pub struct Client { /* allocation, nonce, channels */ }

impl Client {
    pub fn relayed_address(&self) -> SocketAddr;
    pub fn lifetime(&self) -> Duration;
    pub async fn allocate(settings: Settings) -> Result<Client, Error>;
    pub async fn refresh(&mut self) -> Result<(), Error>;
    pub async fn create_permission(&mut self, peer: SocketAddr) -> Result<(), Error>;
    pub async fn bind_channel(&mut self, peer: SocketAddr) -> Result<u16, Error>;
    pub async fn send(&mut self, channel: u16, data: &[u8]) -> Result<(), Error>;
    pub async fn recv(&mut self) -> Result<Event, Error>;
    pub async fn close(self) -> Result<(), Error>;
}
```

`Event` must distinguish application data from a refresh failure or a server
error. A decode error must name the message type and the offset. Preserve the
existing STUN error strings and their assertions where the moved code keeps the
same conditions.

## Acceptance

- The RFC 5769 2.1, 2.2 and 2.4 tests move with the code and pass in
  `pod-turn`. A new fixed test covers the SHA-256 key derivation and
  `MESSAGE-INTEGRITY-SHA256`.
- `pod_proxy::stun` re-exports the moved codec, so `pod-services-watch` builds
  and passes unchanged. The podssh doctor keeps its imports and needs only a
  `pod-proxy` tag bump.
- A mock TURN server test covers the 401 and 438 responses, allocation,
  refresh, permission, channel bind, a Send echo, a ChannelData echo and a 441
  for a changed username.
- A live test against a TURN server named by the caller's settings is skipped
  when no server is configured. It must not use a hardcoded public server.
- `cargo test -p pod-turn` and `cargo test -p pod-proxy` pass after the codec
  move.
- `cargo fmt --all --check`,
  `cargo clippy --all-targets --all-features -- -D warnings`, and
  `cargo test -p pod-turn -p pod-proxy` pass.
- The static-probe build in CI includes the crate, and `examples/static-probe`
  links it.
- The `stun` module keeps its current dependency set when built without the
  `turn` feature.

## Use case

A host can reach UDP services but has no public address, and its only relay is a
TURN server on TCP 443. `podnet forward -L udp:5353=resolver:53 --network
turn://HOST:PORT` listens on the local UDP port and carries each query through
the allocation. The client refreshes the allocation before it expires and
re-sends a request with the fresh nonce when the server returns 438, so a long
run does not fail at the first lifetime boundary.

## References

- `PodUtils/podcrates`, `crates/pod-proxy/src/stun.rs`, `stun_auth.rs`,
  `stun_tests.rs` and `stun_auth_tests.rs`, the codec to move.
- `PodUtils/podnet` issue #485, the deferred TURN allocation, its rules and its
  gate.
- `PodUtils/podssh` issue #214, the integrity ask that landed at `14f65cc4`.
- `PodUtils/podcrates`, `examples/static-probe`, the link list for a new crate.
- `PodUtils/podssh`, `crates/podssh-ws/src/lib.rs`, the `stun` re-export.
- `PodUtils/podssh`, `crates/podssh-cli/src/doctor/nat.rs`, the current
  consumer of the codec.
- `PodUtils/podssh`, T-621 in the work record, the separate RFC 6062 road.
````

Comment of `Azathothas`, 2026-11-12T19:04:02Z:

````markdown
Done in `v0.33.0` (T-377, hand-off #103): the new crate `pod-turn` holds the STUN codec (feature `stun`) and a TURN client of RFC 8656 over UDP and over TLS on TCP (feature `turn`): allocate, refresh, permission, channel bind, Send and ChannelData, the 401 and the 438 answered. `pod_proxy::stun` is a re-export with each name. RFC 6062 (a TCP relay) and the test against coturn are T-380 and T-381.
````

<a id="130"></a>

### #130: [DEFERRED] Serve ECH, shape the ClientHello, and measure the handshake

Opened 2026-11-12T12:33:52Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-490.

````markdown
A relay that answers with a readable name hands the network one fact for free. This group removes that fact, and then measures what the removal bought.

Read at `podcrates` 45b145a and `podssh` ef3666f on 2026-11-12. `crates/pod-tls/src/ech/` (mod, road, cache, config, plus `cache_tests.rs` and `road_tests.rs`) seals a ClientHello for the client, with `SEALED_WAIT` of 10 s and `READ_WITHIN` of 4 s, and falls back to a plain hello. `podssh-ws/src/ech.rs` consumes it. No server-side accept path exists: no source file fetches a config, publishes one, or opens a sealed hello. `pod-tls` is a rustls wrapper (`context.rs` builds the `ClientConfig`, `fragment.rs` splits the ClientHello into records), and no source file in the three trees contains a GREASE value. No source file measures a handshake duration: the tree holds timeouts only (`pod-session/src/far.rs` `HANDSHAKE_LIMIT`, `pod-wg/src/tunnel.rs` `HANDSHAKE_DEAD`).

## Entries

| Capability | Status | What is missing |
| --- | --- | --- |
| Server-side ECH accept | absent | the config publication, the accept, `retry_configs` |
| Browser-shaped ClientHello | absent | the profile set and the comparison harness |
| Handshake duration and first-record size measurement | absent | the measurement and a baseline |

## Rules

- ECH-1: publish a config in an HTTPS/SVCB record and accept a sealed hello on a name the deployment holds.
- ECH-2: on a rejected hello, return `retry_configs`. A rejection with no config leaves the client permanently unable to retry.
- ECH-3: one outer name per deployment. A name shared across deployments is a single observation point for all of them.
- ECH-4: keep the client's 4 s fallback. A client without a config must still connect.
- ECH-5: ECH raises the cost of reading a name. It does not remove the need for a carrier that does not need a name at all, and the deployment notes must say so.
- CH-1: reproduce a profile from a captured ClientHello, not from a specification: extension order, cipher list, groups, signature algorithms, ALPN, padding, and the `key_share` duplication the browser sends on the first flight.
- CH-2: profiles are data files owned by the deployment. A new browser version is a new file, not a patch to a match arm.
- CH-3: any GREASE is random per connection. A constant GREASE value is a stronger signature than none.
- CH-4: compare the emitted hello against the real browser field by field. Do not assert our own output as the reference.
- TIME-1: measure time to first byte, handshake round trips, the size of the first application record, and the ratio of the first 4 KiB.
- TIME-2: record a baseline with the conditions, and fail the check when a value moves past the stated tolerance.
- TIME-3: publish the measurement. A claim of indistinguishability with no number beside it is removed, not softened.

## Gate

- `tests/ech_server.rs`: a local HTTPS record, a sealed hello accepted, and `openssl s_client -msg` showing only the outer name.
- A client with no config completes a plain handshake inside 4 s.
- A ClientHello diff against a captured browser hello of the same version: identical extension list and cipher list.
- A JA4 comparison in the classifier harness lands on the same family.
- A timing run across every road against the recorded baseline.

## Relations

PodUtils/podnet#466 scopes the relay contract that a sealed hello sits in front of. PodUtils/podnet#472 scopes the record layer above it. The ECH client half is already present, so this adds the server half and the measurement rather than a new client.
````

Comment of `Azathothas`, 2026-11-13T02:56:49Z:

````markdown
Transferred from PodUtils/podnet#490 on 2026-11-13. The subject is code of this repository: pod-tls (ech/, fragment.rs). podnet has no entry for it in its work list, and no issue of this repository covered it. It stays deferred.
````

<a id="212"></a>

### #212: pod-turn has no STUN client, so the NAT probe lives in podssh

Opened 2026-11-16T16:16:58Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-802.

````markdown

- Mode: new issue
- Target: PodUtils/podcrates
- Touches PodUtils/podssh (the doctor's NAT line moves onto the library)

### Body

#### Summary
`pod-turn` owns the STUN codec, but it has no STUN client. The only probe in the workspace lives in a command of `podssh`; it never compares the mapped port with the local port, and it calls any two different mapped addresses "hole punching will not work here", including two public addresses on a multi-WAN link. So the workspace cannot answer "what does this NAT do to my mapping, and what does it let back in" with the detail a direct path needs.

`pod-turn` is the PodUtils crate that carries STUN (RFC 8489) and TURN (RFC 8656): the message codec, the XOR addresses, the integrity attributes, and a TURN client with allocations, permissions and channels. `podcrates` is the workspace of Rust crates. A NAT is the device between a host and the internet that rewrites the source address and port of a datagram. Its **mapping** is how it chooses the public address and port for an internal one; its **filtering** is which unsolicited datagrams it lets back in. RFC 5780 defines tests for both.

This adds a `nat` feature to `pod-turn`: one public `probe` that sends Binding Requests from one UDP socket, reads `XOR-MAPPED-ADDRESS`, `OTHER-ADDRESS` and `RESPONSE-ORIGIN`, classifies mapping and filtering, and reports the raw samples. The `podssh` doctor line then prints that report instead of keeping its own copy.

#### Use case
`podcrates` T-499 (open, `TODO/relay.md:5406-5435`) plans a direct UDP path: exchange candidates, punch, and fall back to the relay. `podnet` #469 plans the same in E3-4: exchange candidate addresses, attempt simultaneous UDP sends, verify the path with a nonce, and fall back to the configured relay within 5 s if traversal fails. The choice of "try direct" against "go straight to the relay" depends on the NAT. A wrong answer costs either a working direct path (every flow relayed, added latency and relay load) or five seconds of failed punching on a path that cannot work.

The concrete failure today is a host with two uplinks and two public addresses. Both STUN servers see a different public address, the current verdict says a mapping for each destination and "hole punching will not work here", and the host is treated as symmetric. That host's NAT may be endpoint-independent per uplink, and a peer that learns the address of the uplink in use can reach it. A correct probe groups the samples by mapped address and asks whether the **port** changed inside a group.

The second use is operational: an operator who must choose between a public port and a relay needs the filtering class, which the current probe does not measure at all.

#### Donor mechanism
Source: https://github.com/threatexpert/gonc @ 390e310f5e0f9d81e1be4d31ade14217236cad09.

gonc is a Go network tool with a peer-to-peer mode. Its STUN probe uses six servers, runs them in parallel per network, and analyses the answers with the distinction this proposal needs.

- The server list and the network expansion are fixed: six servers, and `NetworksForStun` turns `any` into `tcp6`, `tcp4`, `udp4` ([easyp2p/stun.go:19-46](https://github.com/threatexpert/gonc/blob/390e310f5e0f9d81e1be4d31ade14217236cad09/easyp2p/stun.go#L19-L46)).
- Each answer is validated before it is believed: the mapped address must not be private, loopback, link-local or unspecified, and must not equal the STUN server's own address ([easyp2p/stun.go:62-80](https://github.com/threatexpert/gonc/blob/390e310f5e0f9d81e1be4d31ade14217236cad09/easyp2p/stun.go#L62-L80)). That rejects a broken or hostile server that echoes the request's source.
- The requests run concurrently, one goroutine per server, under an overall deadline of 2828 ms ([easyp2p/p2p.go:445-466](https://github.com/threatexpert/gonc/blob/390e310f5e0f9d81e1be4d31ade14217236cad09/easyp2p/p2p.go#L445-L466)).
- The analysis groups by `(network, local address, mapped IP)` and nothing else ([easyp2p/stun.go:517](https://github.com/threatexpert/gonc/blob/390e310f5e0f9d81e1be4d31ade14217236cad09/easyp2p/stun.go#L517), [easyp2p/stun.go:536-556](https://github.com/threatexpert/gonc/blob/390e310f5e0f9d81e1be4d31ade14217236cad09/easyp2p/stun.go#L536-L556)). Two public addresses therefore land in two groups and cannot be mistaken for a symmetric NAT.
- Inside one group, a single answer is `easy` when the local port equals the mapped port and `hard` when it does not; several answers with one mapped port keep the same distinction; several distinct mapped ports are `symm` ([easyp2p/stun.go:558-604](https://github.com/threatexpert/gonc/blob/390e310f5e0f9d81e1be4d31ade14217236cad09/easyp2p/stun.go#L558-L604)).

That is the whole lesson: **group by mapped IP first, then compare ports**. The port comparison is what makes `easy` and `hard` different, and it is exactly the test that the `podssh` code omits.

#### Where it lands in PodUtils
PodUtils/podcrates at commit 409e7a11827edab03fc1bce8c456a7cd2155711a.

- The codec is `crates/pod-turn/src/stun.rs`: `binding_request` at `:59`, `message` at `:69`, `binding_success` at `:91`, `parse` at `:106`, `attribute` at `:176`, `mapped` at `:183`, `error` at `:192`, `read_address` at `:208`, `write_address` at `:237`. `message` already writes any attribute, so the three attributes of RFC 5780 need constants and small readers, not a new encoder.
- The TURN client has a mapped address of its own at `crates/pod-turn/src/client.rs:176`, after an allocation. That is not a probe: it needs a TURN server and credentials.
- The features are `default = ["turn"]`, `stun = ["dep:hmac", "dep:sha1", "dep:sha2"]` (the codec, no I/O) and `turn = ["stun", "dep:pod-core", "dep:pod-tls", "dep:tokio", "dep:tracing", "dep:zeroize"]` (`crates/pod-turn/Cargo.toml`). A probe needs `tokio`, `pod-core` for `Target` and `Resolve`, and `tracing`, but no TLS and no `zeroize`.
- The resolver trait is `pod_core::dial::Resolve` at `crates/pod-core/src/dial.rs:199`, exported at `crates/pod-core/src/lib.rs:39`. It has `resolve(host, port, deadline) -> Vec<SocketAddr>`. There is no `Resolver` type in `pod-core`.
- The existing UDP source cannot be reused: `UdpSource::open` takes one server and gives one socket per server (`crates/pod-turn/src/client/settings.rs:169-172`), and `SystemUdp` resolves only the first address (`:178-209`). A probe needs one socket for every server, so it binds its own.
- The probe to replace is PodUtils/podssh at commit 0f2c8a0abb087e7cb6f8da7e1b4b3b56e5b17f9d: `crates/podssh-cli/src/doctor/nat.rs:122-136` binds one IPv4 socket, `:138-198` asks servers in turn and stops at two, `:276-337` is the verdict. The tests are `crates/podssh-cli/src/doctor/nat_tests.rs:116-298`.
- The crate table and the line budget are in `docs/design.md`; rule 12 caps a file at 500 lines (`docs/design.md:73`), so the probe and its classification can share one module only while they fit, and split at that point.

#### Proposal
Add feature `nat = ["stun", "dep:pod-core", "dep:tokio", "dep:tracing"]` and module `src/nat.rs` (split into `src/nat/` if it passes 500 lines).

```rust
// derived from gonc's grouping by (network, local, mapped IP), easyp2p/stun.go:536-604

/// What the NAT does to the source address and port of a datagram.
pub enum Mapping { None, EndpointIndependent, AddressDependent, AddressAndPortDependent, Unknown }

/// Which unsolicited datagrams the NAT lets back in.
pub enum Filtering { EndpointIndependent, AddressDependent, AddressAndPortDependent, Unknown }

/// One Binding Request and what came back.
pub struct Sample {
    pub server: Target,
    pub asked: Option<SocketAddr>,   // the address the request went to
    pub local: SocketAddr,           // this socket's address
    pub mapped: Option<SocketAddr>,  // XOR-MAPPED-ADDRESS, else MAPPED-ADDRESS
    pub origin: Option<SocketAddr>,  // RESPONSE-ORIGIN, if the server sent it
    pub alternate: Option<SocketAddr>, // OTHER-ADDRESS, if the server sent it
    pub rtt: Duration,
    pub said: Option<String>,        // the error, or why there is no answer
}

pub struct Report {
    pub local: SocketAddr,
    pub mapped: Vec<SocketAddr>,     // distinct mapped addresses, in the order seen
    pub mapping: Mapping,
    pub port_preserving: Option<bool>, // mapped port == local port, when mapped is known
    pub filtering: Filtering,
    pub samples: Vec<Sample>,
    pub reason: Option<&'static str>,  // why a class is Unknown
}

pub struct ProbeSettings {
    pub servers: Vec<Target>,        // at least one; the probe uses the first four
    pub tries: u32,                  // 3
    pub wait: Duration,              // 1 s between tries
    pub resolve: Option<Arc<dyn Resolve>>,
    pub limit: Duration,             // 6 s for the whole probe
}

pub async fn probe(settings: ProbeSettings) -> Report;
```

The classification follows RFC 5780 section 4.3 and 4.4, not a guess from two servers:

```text
// mapping, when the first server gave OTHER-ADDRESS = (alt_ip, alt_port)
I   = binding request to (primary_ip, primary_port)
    if mapped(I) == local: Mapping::None
II  = binding request to (alt_ip, primary_port)
    if mapped(II) == mapped(I): Mapping::EndpointIndependent
III = binding request to (alt_ip, alt_port)
    if mapped(III) == mapped(II): Mapping::AddressDependent
    else: Mapping::AddressAndPortDependent
```

- If the server gives no `OTHER-ADDRESS`, the RFC says the test cannot run (section 4.3). Then use the two-server heuristic, and only these outcomes:
  - two different destination IPs with the same mapped `addr:port` -> `EndpointIndependent` (sound: an address-dependent mapping would have changed);
  - the same destination IP with different destination ports: the same mapped `addr:port` -> `Unknown`, reason `needs-other-address`; different mapped ports -> `AddressAndPortDependent`;
  - different mapped IPs -> `Unknown`, reason `different-mapped-ip`. Never `AddressAndPortDependent` from that alone.
- `Mapping::None` is reported when the mapped address equals the local address. The RFC calls that effective endpoint-independent mapping; the separate variant keeps "there is no NAT" apart from "the NAT maps every destination to one address".
- `port_preserving` is computed separately from the first mapped sample: `mapped.port() == local.port()`. It is the donor's easy/hard bit and it stays useful even when the mapping class is `Unknown`.
- Filtering, when `OTHER-ADDRESS` is present: send to the primary address with `CHANGE-REQUEST` set to change IP and port (`0x00000006`). A reply **from the alternate address and port** means `EndpointIndependent`; a reply from the primary address means the server ignored the attribute, and the result is `Unknown`. If there is no reply, send with change port only (`0x00000002`). A reply from the alternate port means `AddressDependent`; a reply from the primary port means the attribute was ignored, and the result is `Unknown`; no reply means `AddressAndPortDependent`. No `OTHER-ADDRESS` means `Unknown`. A filtering test is sensitive to prior state (section 4.4), so it runs on a fresh socket after the mapping tests, in that order.
- The three attributes are `CHANGE-REQUEST 0x0003` (32 bits, bit 2 changes the IP, bit 1 changes the port), `RESPONSE-ORIGIN 0x802b`, `OTHER-ADDRESS 0x802c`, from the IANA registry in section 7.
- A reply is accepted only when it carries the transaction id of the request and is a `BINDING_SUCCESS`. For a plain request it must come from the exact address asked; for a `CHANGE-REQUEST` test it must come from the alternate address and port that the attribute asked for. When `RESPONSE-ORIGIN` is present, it must equal the source address. A mapped address that is private, loopback, link-local, unspecified, or equal to the server's own address is rejected and the sample records why.
- One IPv4 socket for all mapping requests, bound to `0.0.0.0:0`, so the local port and the mapped port are comparable. An IPv6 probe is a separate call with its own `[::]:0` socket and its own report. The filtering tests use a second socket, because their result depends on no prior binding.
- The whole probe is bounded by `limit`; each request by `wait` per try. A host with no answer from any server returns `Report { mapping: Unknown, filtering: Unknown, reason: Some("no-answer"), .. }`, never a guess.
- `crates/podssh-cli/src/doctor/nat.rs` keeps its argument parsing and its exit codes and replaces `ask_each` and `verdict` with `pod_turn::nat::probe`. In PodUtils/podssh at 0f2c8a0abb087e7cb6f8da7e1b4b3b56e5b17f9d, `podssh-ws` already re-exports the codec (`crates/podssh-ws/src/lib.rs:98`), so the dependency direction is unchanged.

#### Acceptance
- Positive, against a local test STUN server with two addresses and `OTHER-ADDRESS`: a client socket whose mapped address equals its local address reports `Mapping::None`; a server that maps every destination to one address reports `EndpointIndependent`; one that maps per destination IP reports `AddressDependent`; one that maps per destination IP and port reports `AddressAndPortDependent`.
- Positive: a test server that changes its port on `CHANGE-REQUEST` only yields `Filtering::AddressDependent`; one that answers from the alternate address and port yields `EndpointIndependent`; one that never answers yields `AddressAndPortDependent`, and a server that ignores `CHANGE-REQUEST` yields `Unknown`.
- Positive: two test servers with different public IPs and one NAT that preserves the port report `Mapping::Unknown`, `reason: different-mapped-ip`, and `port_preserving: true`. This is the multi-WAN case; it must not report `AddressAndPortDependent`.
- Negative: a reply with the wrong transaction id, from a different source address, or with a `RESPONSE-ORIGIN` that disagrees with the source is ignored, and the report says `no-answer` rather than a class.
- Negative: a mapped address that is `10.0.0.1`, `127.0.0.1`, `169.254.1.1`, or the server's own address is rejected. Plant: delete the check and the `10.0.0.1` case must fail.
- Positive: the probe binds one socket and the same local port appears in every mapping sample. Plant: open a socket per request and the assertion on one `local` port fails.
- Positive: the probe finishes within `limit` when every server is silent.
- A live measurement against a public STUN server is proposed, not claimed. No live probe was run for this issue.

#### Out of scope / limits
- No TURN allocation and no relay. This is a probe.
- No binding-lifetime test (RFC 5780 section 3.3) and no `RESPONSE-PORT`. It needs a second socket and a long wait, and no consumer needs the number today.
- No port prediction and no attempt to punch through an `AddressAndPortDependent` NAT.
- One fresh source port at one instant, as the RFC says. A NAT can behave differently under load or per port, and section 4.1 recommends a port idle for 15 minutes for the cleanest test. The report is a sample, and the type says `Unknown` when the sample cannot support a class.
- IPv4 is the first target because T-499 is UDP/IPv4. The API takes `SocketAddr`, so IPv6 works, but only IPv4 gets the tests above.
- Linux only for the local test server. The probe itself is portable.

#### Evidence
- Observed: `podssh` binds `(Ipv4Addr::UNSPECIFIED, 0)`, stops after two mapped answers, and the verdict compares `a != b` before anything else (`crates/podssh-cli/src/doctor/nat.rs:122-136`, `:276-300`). It never reads `a.port()` against `own.port()`.
- Observed: the same verdict says "its port" when the addresses share an IP and "its address" when they do not, and in both cases prints "hole punching will not work here" (`:296-303`).
- Source: the donor lines above, and RFC 5780 sections 4.3, 4.4 and 7 for the tests and the attribute numbers, read from `https://www.rfc-editor.org/rfc/rfc5780.txt`.
- Inferred: a multi-WAN host is falsely classified as symmetric; that follows from the comparison on `a != b` and was not measured on such a host.
- Unverified: how many public STUN servers return `OTHER-ADDRESS` today. The RFC requires a server without a second IP to omit it, so the fallback is not optional.
- Not run: no PodUtils build or test, and no live STUN request, for this issue.
````

Comment of `Azathothas`, 2026-11-16T16:29:57Z:

````markdown
Verified against the tree; the record has it as T-802 (M2, before T-499, the NAT traversal).

Corrections:
- `pod-turn` has no STUN client and no NAT class: true. But it is not the only probe: `crates/pod-services-watch/src/stun.rs` has a Binding client (one server, no class).
- The probe takes the caller's datagrams (a `UdpSource`, the system's by default), not a socket that it binds itself: the caller gives the way out (design rule 5).
- A socket bound to `0.0.0.0` has no local address to compare with the mapped one: the probe finds its local address by a connect of the socket.
- podcrates writes its own code from the mechanism of RFC 5780; it takes no code of the project that the issue names.
````

<a id="213"></a>

### #213: the pod-link ARQ has no forward erasure code

Opened 2026-11-16T16:17:01Z by `Nemo-010`. Source: the `issue` member of the issue events of the GitHub API, read at 2026-12-25.
Entries: T-803.

````markdown

- Mode: new issue
- Target: PodUtils/podcrates

### Body

#### Summary
The selective-repeat ARQ of `pod-link` recovers a lost fragment only by waiting for its retransmission timer. On a carrier that loses one to five percent of datagrams, every loss stalls the ordered stream for at least one RTO, which is 200 ms after a round-trip sample and 1 s before it. Add an opt-in adaptive XOR parity datagram: after a group of small `DATA` fragments the sender emits one parity, and the receiver rebuilds one missing fragment of the group without waiting. The sender turns parity on only while its measured loss is above a threshold and off below a lower one, so a clean link pays nothing.

`pod-link` is the PodUtils crate that carries one byte stream over a datagram carrier that can lose, reorder and duplicate. Its ARQ is selective repeat: a 32-bit sequence, a 256-frame window, an ACK with a bitmap, an RTO per frame, and 8 retries before the link ends with `Timeout`. `FEC` here is forward erasure coding: extra data that lets the receiver rebuild a lost packet from the others, without a round trip. The ARQ currently has none. `grep -rn 'fec|FEC|parity'` over `crates/pod-link/src` finds stream-id parity and the TODO "parity list", which is feature parity, not a code.

#### Use case
A `pod-link` over the DNS carrier or the ICMP echo carrier loses datagrams at the rate of the path. A lost fragment blocks every later record, because the stream is ordered; the reader waits for the RTO and the retransmission. A 1% loss on a 1 s RTO adds a second to a request that should take milliseconds, and the tail is what a user notices.

With a parity group of 4 to 16 small fragments, one loss in the group is rebuilt as soon as the parity arrives, which is the same burst. The read does not wait for the RTO. A second loss in the group cannot be rebuilt and the ARQ retransmits as it does today, so the code never makes a loss worse.

The gate matters as much as the code. On a clean link the sender sends no parity at all: the loss estimate stays below the threshold, the group is empty, and the only cost is one branch per sent frame. That is the difference between a feature an operator can leave on and one that taxes every byte.

#### Donor mechanism
Source: https://github.com/JohnWatsoon/WatTunnel @ 77a374660d45f398e5a36bccae7c48e2e6b15c2c.

WatTunnel is a Go tunnel tool with its own reliability layer. Its FEC is adaptive: an XOR parity after a burst of small packets, a loss gate, and a group size that follows the loss rate.

- The frame sits alone in its packet, is not ack-eliciting, and an older peer stops at the unknown type without losing anything else. The header is `type, n, 10 bytes of base, 16 x (2 + 2)`, so 80 bytes at worst ([wat/fec.go:1-44](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec.go#L1-L44)).
- The group size is `k = clamp(0.2 / loss, 4, 16)`: the more loss, the smaller the group, because a second loss in a group is unrepairable ([wat/fec.go:94-99](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec.go#L94-L99)).
- The loss estimate is an EWMA in 1/256 steps: `onAck` lowers it, `onLoss` raises it ([wat/fec.go:102-103](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec.go#L102-L103)).
- The gate opens only when `loss > onLoss` and closes when `loss < offLoss`; a decision holds for at least 2 s, and the first decision is immediate ([wat/fec.go:60-93](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec.go#L60-L93)). With the default 2% on and 0.5% off and an initial estimate of 2%, a clean link starts closed.
- Only small plaintexts are covered: a packet over `maxPlain - fecHdrMax` is skipped, so a full bulk packet gets no parity and the overhead stays off the throughput path ([wat/fec.go:107-120](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec.go#L107-L120)).
- The receiver keeps the last 64 plaintexts only while parity is arriving, extends that window by 15 s on each parity, skips members it already has, refuses to repair two missing members, and re-parses the rebuilt plaintext before taking it ([wat/fec.go:122-135](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec.go#L122-L135), [wat/fec.go:180-249](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec.go#L180-L249)).
- The tests are the specification: 60 trials of a random group of 1 to 16 with one loss rebuild byte-exactly and count 60 recovered from 60 parity ([wat/fec_test.go:13-83](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec_test.go#L13-L83)); two losses in one group recover nothing and corrupt nothing ([wat/fec_test.go:85-114](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec_test.go#L85-L114)); at 2% loss the p95 of 200 three-flight exchanges is at least 20% lower with FEC ([wat/fec_test.go:405-430](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec_test.go#L405-L430)); a clean link sends 0 parity and a 10% loss link opens the gate ([wat/fec_test.go:432-450](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec_test.go#L432-L450)); a bulk upload at 2% loss is within 5% of the rate without FEC and parity is at most 5% of packets ([wat/fec_test.go:477-491](https://github.com/JohnWatsoon/WatTunnel/blob/77a374660d45f398e5a36bccae7c48e2e6b15c2c/wat/fec_test.go#L477-L491)).

Those numbers are donor-reported. None of them was measured on `pod-link`, and this issue claims none of them.

#### Where it lands in PodUtils
PodUtils/podcrates at commit 409e7a11827edab03fc1bce8c456a7cd2155711a.

- The wire forms are `DATA=1`, `FIN=2`, `ACK=3`, `PROBE=4` (`crates/pod-link/src/arq/wire.rs:25-30`), with `DATA_HEADER=9`, `FIN_LEN=5`, `ACK_LEN=39`, `SACK_BITS=256`, `MAX_FRAGMENT=1024`, `MIN_FRAGMENT=32` (`:38-47`). `Datagram` is at `:80`, `wire_len` at `:93`, `encode` at `:103`, `decode` at `:136-160`. `decode` rejects a kind it does not know, which is what makes a new kind additive for an old peer.
- `Arq::on_datagram` decodes and then routes, and it drops an unknown form with `stats.dropped += 1` (`crates/pod-link/src/arq/machine.rs:55-80`). The raw `bytes` are in hand at that point.
- The sender's datagrams come from `Sender::poll_transmit` (`crates/pod-link/src/arq/send.rs:223-277`); `Arq::poll_transmit` calls it after an ACK (`crates/pod-link/src/arq/machine.rs:88-98`), and the stream loop calls that until the batch is full (`crates/pod-link/src/arq/stream.rs:365-398`). A parity returned from `poll_transmit` therefore rides the same batch, and no timer is needed to flush it.
- The receiver is `Receiver { next, slots, partial, .. }` with 256 slots (`crates/pod-link/src/arq/recv.rs:16-36`), `on_frame` at `:65`, `deliver` at `:93`, `ack` at `:136`.
- `ArqSettings` is `Copy, PartialEq, Eq` (`crates/pod-link/src/arq/settings.rs:26-60`), with a `check` that returns typed errors (`:84-130`). Three test files build a full literal and must name a new field: `crates/pod-link/tests/dns_resolver.rs:123`, `crates/pod-link/tests/common/dns.rs:31`, `crates/pod-link/tests/common/icmp.rs:22`. Every other site uses `..ArqSettings::default()`.
- `Stats` is `Copy, Default, PartialEq, Eq` with u64 counters (`crates/pod-link/src/arq/stats.rs:5-29`). `ArqHandle::stats` is `crates/pod-link/src/arq/stream.rs:135`.
- The file cap is 500 lines (`docs/design.md:73`). `send.rs` is 388 lines and `recv.rs` 196, so the code must live in a new `src/arq/fec.rs`, not grow either.
- The design already allows a wire change in any version (`docs/design.md:33-35`, rule 3).
- The ARQ summary and the README describe the four forms and the settings (`crates/pod-link/src/arq.rs:1-16`, `crates/pod-link/README.md:383-441`); both gain the fifth form and the `fec` field.

#### Proposal
Add `fec: Option<FecSettings>` to `ArqSettings`, default `None`. Both ends must set it; there is no negotiation.

```rust
// derived from WatTunnel's adaptive XOR parity (wat/fec.go:1-249)

/// Small DATA datagrams covered by one XOR parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FecSettings {
    pub min_k: u8,           // 4; a group of at least this many
    pub max_k: u8,           // 16; a group of at most this many
    pub on_loss_bp: u16,     // 200 = 2%; the gate opens at or above this
    pub off_loss_bp: u16,    // 50 = 0.5%; the gate closes below this
    pub dwell: Duration,     // 2 s; a decision holds this long
    pub keep: Duration,      // 15 s; the receiver keeps wires after a parity
    pub max_covered: usize,  // 512; a DATA wire longer than this is not covered
}

impl Default for FecSettings {
    fn default() -> Self {
        Self { min_k: 4, max_k: 16, on_loss_bp: 200, off_loss_bp: 50,
               dwell: Duration::from_secs(2), keep: Duration::from_secs(15),
               max_covered: 512 }
    }
}
```

The new datagram is kind `5`, `PARITY`:

```text
PARITY | 5 | base u32 | n u8 | n x (delta u16, len u16) | parity bytes to the end |

  delta = seq - base, one entry for each member of the group
  len   = the wire length of that DATA, 1 to DATA_HEADER + MAX_FRAGMENT
  header = 6 + 4n bytes; 70 at n = 16
  parity = XOR of the wire bytes of the members, padded with zeros to the
           longest, then cut to max(len)
```

- `advance`: a DATA is eligible when its wire length is at most `max_covered`. The first ineligible DATA closes the current group and is not covered.
- Sender: after emitting a first-time `DATA`, push its `Datagram` clone into the open group. When the group reaches `k` or the send queue becomes empty (the tail), XOR the members' encoded wires and queue one parity for the next `poll_transmit`. A sequence already in the group is not added twice. A parity is not in `flight`, is not acknowledged, and is not retransmitted.
- The receiver keeps the last 64 wire `DATA` datagrams only after it has seen a parity; each parity extends `keep`. A parity does not set `ack_due`. A `PARITY` with 0 or more than 16 entries, a length over `DATA_HEADER + MAX_FRAGMENT`, an entry whose `len` exceeds the parity length, or a `base + delta` that overflows is dropped and counted, not a protocol error.
- Recovery: compute the members that the receiver does not have. None: ignore. More than one: count `fec_dropped` and leave it to the ARQ. Exactly one: zero-pad each present member's wire to the parity length, XOR them with the parity, and if one is present but not in the ring, count `fec_dropped`. Otherwise truncate the XOR to the missing member's `len`, decode it as a `DATA`, check its sequence, then feed it to the ordinary `on_frame`. The ARQ delivers it as if it had arrived.
- Gate: the sender's estimate starts at 0 and the gate starts closed. A valid new ACK lowers the estimate by `loss / 256`; a fast retransmit or a timeout raises it by `(1 - loss) / 256`. The gate opens when the estimate is at or above `on_loss_bp` and closes below `off_loss_bp`, with a decision held for `dwell`. This differs from the donor's 2% starting point: starting closed is what makes a clean link send no parity, which is the donor's own asserted behaviour.
- `k = clamp(2000 / loss_bp, 4, 16)`, using the estimate in basis points with a minimum of 1. At 2% that is 10, at 5% it is 4, and at 0.5% it is 16.
- The first group after the gate opens cannot be rebuilt, because the receiver did not keep the wires while no parity was arriving. The ARQ retransmits it. The same applies when the gate closes and reopens. State it; the donor has the same limit.
- Counters: `Stats.fec_sent`, `fec_recovered`, `fec_dropped`, and a `fec_on: bool` that follows the gate. Expose them through `ArqHandle::stats`; no new output.
- `check()` rejects `min_k < 1`, `min_k > max_k`, `max_k > 16`, `off_loss_bp >= on_loss_bp`, `max_covered < DATA_HEADER + MIN_FRAGMENT`, `max_covered > DATA_HEADER + MAX_FRAGMENT`, `dwell == 0`, and `keep <= dwell`, with new typed `ArqSettingsError` variants like the existing ones.
- Interoperability: an old peer decodes kind 5 as `UnknownKind`, drops it, and adds one to `Stats::dropped` per parity. Its data path is unchanged. A new sender with FEC on to an old peer wastes the parity bandwidth and gains nothing; the caller can keep `fec: None` for a mixed fleet. No capability bit is added to the handshake.

#### Acceptance
- Positive: with `datagram::lossy::Lossy` at 2% loss and a fixed seed, one lost `DATA` in a group of `k` is rebuilt byte-exactly, the reader gets the record, and `fec_recovered` is 1.
- Positive: a clean shim sends zero parity and `fec_on` is false.
- Positive: 10% loss opens the gate, parity is sent, and `fec_on` is true.
- Positive: `k` at 2% is 10, at 5% is 4, and at 0.5% is 16.
- Negative: two losses in one group rebuild nothing, `fec_recovered` does not increase, and the bytes that the reader receives are still correct, because the ARQ retransmits. The test asserts both the count and the data.
- Negative: a parity that arrives after the frame was delivered changes nothing and is not double-counted.
- Negative: a parity with `n = 0`, `n = 17`, a length of 1025, or an entry `len` over `DATA_HEADER + MAX_FRAGMENT` is dropped, counted in `fec_dropped`, and does not end the ARQ.
- Negative: a parity whose single missing member was already evicted from the 64-entry ring counts `fec_dropped`; the ARQ retransmits; the data is correct.
- Negative: a peer built without the kind 5 arm drops the parity as an unknown datagram and the link still carries data. Plant: remove the kind 5 arm from the decoder and the test must still pass the data, which proves the additive property.
- Plant: XOR two of the group members twice, or skip one, and the byte-exact rebuild test must fail.
- Plant: leave the gate always on and the clean-link test must fail on `fec_sent == 0`.
- A PodUtils p95 measurement at 2% loss is proposed, not claimed. The donor's 20% is donor-reported.

#### Out of scope / limits
- No FEC for the TLS record layer or for `pod-link`'s stream frames. This is the ARQ's datagrams only.
- No Reed-Solomon and no multiple-loss repair. One parity repairs one loss per group; a second loss falls back to the ARQ.
- No congestion-control claim. FEC adds bytes; the congestion window and pacing are T-515, and a policy that counts parity as a probe is not part of this change.
- No FEC by default. A clean link keeps today's exact bytes.
- No coverage of full-size bulk fragments by default (`max_covered = 512`). Raising it is a caller decision with a carrier-MTU consequence.
- Not in `podnet` #495 (sidecar: desync, padding, bonding) or #468 (the ARQ's existence). This extends the ARQ of #468.

#### Evidence
- Observed: the four wire kinds are 1 to 4, `decode` rejects an unknown kind, and `on_datagram` drops the unknown form with one `dropped` (`crates/pod-link/src/arq/wire.rs:25-30`, `:136-160`; `crates/pod-link/src/arq/machine.rs:55-80`).
- Observed: the sender's `poll_transmit` and the stream loop feed a batch from it, so one more datagram needs no new timer (`crates/pod-link/src/arq/send.rs:223-277`, `crates/pod-link/src/arq/stream.rs:365-398`).
- Observed: no FEC, parity or erasure code exists in `crates/pod-link/src`; the only "parity" matches are stream-id parity and a TODO about feature parity.
- Source: the donor lines above. The donor's tests are quoted as donor results, not as PodUtils measurements.
- Inferred: a single lost fragment stalls the ordered stream until its RTO, which the README states as the ARQ's behaviour (`crates/pod-link/README.md:400-408`). The latency that removes was not measured here.
- Unverified: the receiver's memory cost at 256 streams with a 64-wire ring. Each stream opens the ring only after a parity, so a clean link pays nothing; a lossy link with 256 active streams can hold 256 x 64 x 512 bytes, about 8 MiB, and that number is a calculation, not a measurement.
- Not run: no PodUtils build, test or benchmark for this issue.
````

Comment of `Azathothas`, 2026-11-16T16:30:00Z:

````markdown
Verified against the tree; the record has it as T-803 (M2, after T-515, the congestion window of the ARQ).

Corrections:
- Not each loss waits for its RTO: the sender has a fast retransmit with a threshold of 3 (`crates/pod-link/src/arq/send.rs`). A loss at the tail of a burst waits for its RTO; the parity datagram helps there.
- The ARQ is one for each link, not one for each stream: the ring of the receiver is about 32 KiB for each link, not 8 MiB.
- `crates/pod-link/README.md` lines 400 to 408 are the table of the settings; they do not state the stall.
- Only the sender needs the setting; there is no compatibility with an old peer to keep.
- The bytes of the parity datagrams count in the congestion window of T-515.
- podcrates writes its own code from the mechanism; it takes no code of the project that the issue names.
````
