# pod-relay-core

The sans-IO core of the three relays of PodUtils (the ruling "Relays",
GitHub #312; calls C1681 to C1684): the ssh relay, the Tailscale DERP relay
and the iroh relay. The daemon `pod-relay-serve`, each middleware and each
Worker link this crate, so that each one takes the same tokens and the same
facts.

The module `ssh` comes from podssh's relay role (`SOURCES`; T-036). The
other modules are new code. The form of the token is the operator's spec of
GitHub #312.

## Rules

* No tokio, no clock and no randomness of its own. The caller gives the
  time (`now_ms`, milliseconds since the epoch) and each secret.
* No variable of the environment, no global, no output.
* `#![forbid(unsafe_code)]`. The dependencies are `hmac`, `serde`,
  `serde_json`, `sha2` and `zeroize`, pure Rust.
* The crate builds for each native target and for
  `wasm32-unknown-unknown` (call C1684; the CI class is T-3101).

## `token`: the `ephm1` token

A token is `ephm1.EXPIRY.SCOPE.MAC`:

| Part | Rule |
| --- | --- |
| EXPIRY | the decimal milliseconds since the epoch at which the token ends; no leading zero; at most 2^53 - 1 |
| SCOPE | `forward` (the ssh relay) or `iroh` |
| MAC | the lowercase hex (64 digits) of HMAC-SHA256 under the bytes of the secret of the scope, over `ephm-token-v1`, a newline, EXPIRY, a newline, SCOPE |

A token minted by a Worker is taken by a middleware of the same scope, and
the reverse, when both hold the same secret.

```rust
use pod_relay_core::token::{self, Scope, Secret};

let secret = Secret::new(b"the MINT_SECRET of the deployment, 32 bytes or more")?;
let text = token::mint(&secret, Scope::Forward, now_ms, 3_600_000)?;
let taken = token::verify(&[secret], Scope::Forward, &text, now_ms)?;
assert_eq!(taken.secret, 0);
```

* `Secret::new(bytes)`: a secret of 32 bytes or more, or
  `Error::ShortSecret`. No format shows its bytes, and they are wiped when
  the value drops.
* `mint(secret, scope, now_ms, life_ms)`: a life of 1 ms to 72 hours
  (`LIFE_MAX_MS`, 259200000), or `Error::Life`; an expiry after 2^53 - 1
  is `Error::Time`.
* `verify(secrets, scope, token, now_ms)`: `secrets` is the list of the
  secrets of the relay's scope, the current one first and the one before
  it second, so that a rotation does not end each live token at once.
  `Verified::secret` is the index of the secret that took the token.
  The relay takes a token while `now < EXPIRY <= now + 72 h + 5 min`
  (`AHEAD_MAX_MS`, 259500000): the 5 minutes (`SKEW_MS`, 300000) let a
  relay take a token of a minter whose clock is ahead (call C1708). The MAC
  is compared with each secret in constant time.
* `mac(secret, exp_ms, scope)`: the MAC alone.

### `token::plain`: the form of a Worker

The four functions of the operator's Worker (GitHub #312), over the typed
core, so that a Worker ports its code line by line. Each one gives `None`
where the typed core gives an error or a refusal.

```rust
use pod_relay_core::token::plain;

let (text, exp) = plain::issue(secret, "iroh", now_ms, ttl_ms).ok_or(Bad)?;
let token = plain::from_request(authorization, query_token).ok_or(NoToken)?;
let exp = plain::verify(secret, token, "iroh", now_ms).ok_or(Refused)?;
```

| Function | Gives | `None` for |
| --- | --- | --- |
| `mac_hex(secret, exp_ms, scope)` | the MAC | a short secret, a scope out of the set |
| `issue(secret, scope, now_ms, ttl_ms)` | `(token, exp)`; a `ttl_ms` of more than 72 hours is cut to 72 hours | a short secret, a scope out of the set, a `ttl_ms` of 0, an expiry after 2^53 - 1 |
| `verify(secret, token, scope, now_ms)` | the expiry of a live token | each refusal of the typed `verify`, a short secret, a scope out of the set |
| `from_request(authorization, query_token)` | the value of `Authorization: Bearer TOKEN` (the scheme in each case), else the query token; each one trimmed of spaces and tabs | an empty value; a header of another scheme with no query token |

`plain::verify` takes one secret. In a rotation, use the typed `verify`
with the list of secrets. `issue` cuts a long life; the typed `mint`
refuses it (`Error::Life`).

### The refusals

The checks run in this order. Each refusal has its own kind and one line.
No line holds the token, its MAC or a secret.

| Kind | Line |
| --- | --- |
| `form` | the token does not have the form ephm1.EXPIRY.SCOPE.MAC |
| `scope` | the scope of the token is not forward or iroh |
| `other-scope` | the token is for a different relay |
| `mac-form` | the MAC of the token is not 64 lowercase hex digits |
| `expired` | the token is expired |
| `too-far` | the expiry of the token is more than 72 hours and 5 minutes after now |
| `no-secret` | the relay has no secret for the scope of the token |
| `mac` | the MAC of the token is not correct |

### The vectors

`vectors/tokens.json` holds the two vectors of the spec and the edges: one
ms before and at the expiry, 72 hours and one ms ahead (in the skew),
exactly 72 hours and 5 minutes ahead and one ms more, a
scope of another relay, a scope out of the set, an uppercase MAC, a short
MAC, a changed MAC, a short secret, a life out of bounds, and the previous
secret of a rotation. Each `verify` vector gives its own `now_ms` and the
parts of its token (a file holds no whole token). The kinds:

* `mac`: `secret`, `exp`, `scope`; the `mac`.
* `mint`: `secret`, `scope`, `now_ms`, `life_ms`; the `exp` and the `mac`,
  or the `error` kind.
* `verify`: `secrets` (the current one first), the relay's `scope`,
  `parts`, `now_ms`; `valid`, and the index `secret` or the `refusal`
  kind.
* `issue` (`plain::issue`): `secret`, `scope`, `now_ms`, `ttl_ms`; the
  `exp` and the `mac`, or `refused`.
* `request` (`plain::from_request`): `authorization` and `query`, each
  text or null; the `token`, or null.

A secret in the file is text; its bytes are its UTF-8. Three readers check
the file: `tests/vectors.rs` here, the test `wire_vectors` of `pod-relay`,
and `scripts/check-wire-vectors.py` with Python's `hmac`. The file is part
of `docs/wire.md` (section 3, and the digest of section 8).

Each release of podcrates attaches the file as the asset
`pod-relay-core-tokens.json`, with its line in `SHA256SUMS` and in the
release index. The CI of a Worker fetches it by tag.

## `middleware`: the middlewares of a deployment

A Worker has a `MIDDLEWARES` list. From the colo that answers, it probes
`https://HOST/health` of each middleware of its road, keeps the state in
the cache of the colo, and publishes the order. The module does no I/O and
reads no clock: the caller does each GET and gives the status, the body,
the time of the GET and `now_ms`.

```rust
use pod_relay_core::middleware::{self, Relay, Settings, Table, plan, probe, shape};

let list = middleware::list(env_middlewares)?;
let settings = Settings::default();
for m in table.due(&list, Relay::Ssh, now_ms, &settings) {
    // The caller gets https://HOST/health with a timeout of settings.timeout_ms.
    let result = probe(status, &body, elapsed_ms, Relay::Ssh, &settings);
    table.observe(&m.name, end_ms, result, &settings);
}
let plan = plan(&list, &table, Relay::Ssh, now_ms);
let pool = shape::ssh_pool(&plan, own_entries);
let listed = shape::middlewares(&plan);
```

* `list(json)`: a JSON array of `{name, host, region, colo, roads, ipv4,
  ipv6}`; `name` and `host` are necessary. An empty `roads` serves each
  road. The errors: `json`, `name`, `host`, `twice`.
* `judge(status, body, relay)`: healthy is a 200 JSON object whose `ok` is
  not `false`, whose `paused` is not `true`, and whose `roads.ROAD` is not
  `false` (ROAD: `forward` for ssh, `derp` for ts, `iroh` for iroh).
  `probe` adds the timeout; `faster` joins two GETs back to back.
* The state of a middleware (`Table`, serde data for the cache):

| Setting | Default | Rule |
| --- | --- | --- |
| `timeout_ms` | 2500 | a longer GET is `timeout` |
| `retry_ms` | 30000 | the time between two probes of one middleware |
| `slow_ms` | 150 | `preferred` when the time is under this value (`MIDDLEWARE_SLOW_MS`) |
| `leave_slow_ms` | 200 | a `preferred` one becomes `slow` only over this value |
| `samples` | 5 | the healthy samples that the state keeps |
| `window_ms` | 600000 | the age after which a sample is dropped |

  The time of a middleware is the minimum of its samples. A failed probe
  makes it `down` at once and clears its samples. A middleware with no
  probe is `unknown`.
* `plan`: the `preferred` middlewares (fastest first), the own hosts, the
  `slow` middlewares (fastest first). At the ts relay the own hosts go last
  (`Relay::own_last`). A `down` or `unknown` middleware is
  out of the order (`Plan::left_out`). `Plan::without_middlewares` gives
  the knob `?middlewares=0`; `shape::pin` gives `?relay=NAME`.
* The shapes: `shape::middlewares` (the `middlewares` list of
  `/relays.json` and `/health`, with `state`, `probe_ms`,
  `probe_median_ms`, `samples`, `reason`, `checked` and `cached`);
  `shape::ssh_pool` (`pool` entries with `"kind": "middleware"`, `state`
  and `probe_ms`); `shape::ts_hosts` (`wss://HOST/derp`);
  `shape::iroh_hosts` (`https://HOST`); `shape::derp_map` (region 900
  with each middleware that is not `down`, never a host of the Worker).

`vectors/middlewares.json` holds the lists, the judgements, the states
after each probe, the probes that are due, and one order with its shapes
for each relay. `tests/middleware_vectors.rs` reads it, and the test
`middleware_core` of `pod-relay` reads the `pool` that this module writes.
Each release attaches the file as the asset
`pod-relay-core-middlewares.json`.

## `contract`: the facts of each relay

`contract::ssh`, `contract::ts` and `contract::iroh` hold the constants of
the contract of each relay (call C1683): the version, the paths, the
limits, the close codes with their reasons and sides, and the token form
(`contract::token_json`). A protocol fact is a constant here. A fact of a
deployment (hosts, middlewares, colos, the pin of the contract document)
is data of `pod-services` (`ajam-relay.toml`, `ajam-ts-relay.toml`,
`ajam-iroh-relay.toml`).

`ssh::LIMITS` has no cap of the bytes of a session: `ssh::NO_BYTE_CAP`,
9007199254740991, for the forward road and for the reverse one
(`ssh::REVERSE_BYTES`, the member `max_reverse_session_bytes`).
`ssh::REVERSE_QUEUE` is the member `reverse_queue_bytes`: the bytes that can
wait at the relay for one receiver of the reverse road. The contract has 1 MiB
(`ssh::reverse::BACKPRESSURE_BYTES`), and a relay can publish more.
`ssh::UNPUBLISHED_SESSION_BYTES`, 64 MiB, is what a client counts on at a
relay that does not publish its cap. `Limits::published` gives the limits as
a document writes them.

`ssh::options` has the options of a client on the forward road and the hosts
that offer them, as the member `forward` of the contract in
`relay-facts.json`: the Worker offers `?taken=frame` (`forward.taken` of its
`/relays.json`) and not `?end=frame` (no `forward.end`); `podrelay` offers both.
`ssh::flow` has the queues of the Worker; a middleware holds none.

`ssh::path::RENEW` is the renewal of a pair, by the node token or the stop
token in the `X-Relay-Token` header or in `?token=`.

```sh
curl -X POST -H "X-Relay-Token: $TOKEN" "$RELAY/v1/renew/$NAME"
```

`ssh::reverse` has the replacement of a node: `REPLACE` (the query
`replace=1`), `REPLACE_EVERY_MS`, `NODE_AGE_HEADER` and `REPLACED`, the
Close of the older socket. `ssh::ids::Ids` gives the ids of the sessions of
one node's socket, and knows each id that it gave without keeping it.

`contract::facts::document` makes one JSON document from the constants
and the facts of each deployment that the caller gives:
`vectors/relay-facts.json` (schema `relay-facts.v1`). Its parts:

| Copy | Part of `relay-facts.json` |
| --- | --- |
| podssh `relay-limits.toml`; the `limits` of `/relays.json` of a Worker | `relays.ssh.contract.limits` |
| podssh `relay-facts.toml`: the pin | `relays.ssh.deployment.pin` |
| podssh `relay-facts.toml`: the paths, the caps and closes of the reverse road | `relays.ssh.contract.paths`, `.reverse`, `.closes` |
| the `MIDDLEWARES` of a Worker | `relays.NAME.deployment.middlewares` |

Three tests stop a drift. `tests/contract.rs` checks the contract parts
of the file against the constants. The test
`relay_facts_json_equals_the_model` of `pod-services` checks the whole
file against the model, and its tests tie each fact of a deployment that
the contract also names (the limits, the versions) to the constant. The
test `contract` of `pod-relay` ties the caps and the table of closes of
the reverse road to the constants. To write the file again:
`cargo test -p pod-services --test relay_facts -- --ignored write_the_generated_files`.
Each release attaches the file as the asset
`pod-relay-core-relay-facts.json`.

## `docs`: `llms.txt` and `llms-full.txt` of each host

`docs::files(site, live)` writes the two documents of a host: `index`
(`/llms.txt`) and `full` (`/llms-full.txt`). The Worker of each relay,
each middleware and the daemon call it for each request, so each host
serves the same text for the same facts.

```rust
use pod_relay_core::docs::{self, Kind, Live};

let site = docs::site(&deployments, request_host).unwrap_or_else(|| docs::Site::new(&mine, Kind::Middleware, request_host));
let plan = pod_relay_core::middleware::plan(&list, &table, site.relay, now_ms);
let files = docs::files(&site, &Live { plan: Some(&plan), ..Live::of(site.kind, site.relay) });
```

* `docs::site(deployments, host)`: the relay and the kind of the `Host`
  of the request. The origin or another host of a deployment is a
  `Kind::Worker`; a middleware host is a `Kind::Middleware`; another name
  gives `None`. `contract::facts::deployments(doc)` reads the deployments
  from `vectors/relay-facts.json`.
* `docs::authority(host)`: the `Host` in lower case when it is a name, an
  address or `[v6]` with a port or none (at most 261 bytes); else
  `relay.invalid`. No other text of the client goes into a document.
* `Live`: the live state of the host. `plan` is the state of the
  middlewares as the colo sees them (a Worker); `None` lists them with no
  state. `mint`, `reverse` (the reverse road of the ssh relay),
  `stun_port`, `qad_port` and `server` (the program and its version).
  `Live::of(kind, relay)` gives the values of the contract for a kind.

The text is ASCII and holds the facts of the contract, of the deployment
and of `Live` only. The golden files are `vectors/docs/RELAY-KIND.llms.txt`
and `.llms-full.txt` for each relay and each kind. To write them again:
`cargo test -p pod-relay-core --test docs -- --ignored write_the_generated_files`.

## `ssh`: the pure parts of the ssh relay role

The decisions of podssh's relay role (`crates/podssh-relay/src/serve/` at
`3a7306b`) that need no socket and no clock (call C1767). The roads on
tokio call them; a Worker can call them too.

* `routes`: the table of the routes (`ROUTES`, `classify`), the reach of
  each under a cover (`Reach`), the path of each road (`path`), and the
  `serves` of each road. DERP and iroh answer only where the caller's
  `Served` turns them on. A probe of DERP or iroh keeps its connection
  where `keeps_probe` says so (HTTP/1.1, GET or HEAD, no body, no
  `Connection: close`), with `kept_answer` and `KEPT_PROBE_IDLE_MS`.
* `target`: the path form of a token (`/t/<token>/...`, `path_token`), the
  token of a request (`token_of`: the header `X-Relay-Token` wins over
  `?token=`), and the absolute form of a request-target (`origin_form`).
* `asked`: the target and the options of `/connect/...` (`asked`): a bad
  target by its form is `None`, a `400`.
* `policy`: what the role dials. `bad_target` refuses a target by its form
  before any resolver; `checked` takes what the caller's resolver found and
  gives the addresses to dial or `Refused` (`403`, or `502` for the role's
  own fault); `public` is the list of the addresses of the public internet.
* `ranges`: a range of addresses, `ADDR/BITS`, strict for a flag.
* `brake`: 120 attempts of one address (an IPv4 address, or a /64) in a
  sliding minute on the caller's `Clock`, with `Retry-After`; a wrong token
  is a strike.
* `slots`: the open connections of a listener, by address and in all; a
  `Slot` gives its place back when it drops. `now_ms` is the caller's.
* `proof` (feature `proof`): the proof of an Ed25519 key for a request: the
  bytes that it signs, and the check. The mint for keys and the nets take it.
* `nets` (feature `nets`, on by default): the nets of a public relay
  (`docs/relay-nets.md`). `nets::index` reads and writes the signed text,
  `nets::sshsig` checks its signature, `nets::record` decides a put and has
  the file of a record, and `nets::table::Nets` holds the records with their
  limits. `pairs::Net` is the net of a pair: `Pairs::make_in`, `draw_in` and
  `part`. The vectors are `vectors/net-index.json`.
* `pairs`: `Pairs::stop` ends a pair by the word of its owner and marks it until
  the end that it had; `Pairs::was_stopped` says so for the right node token
  alone. The words are `contract::ssh::reverse::PAIR_STOPPED` and `FORBIDDEN`.
* `owner`: the token of an owner of labelled pairs (`own1`): `mint`, `verify`,
  `Owner::of_key`, and the words of each refusal.
* `pairs`: `Pairs::make_as` takes a `Wish`: a label, an end that no renewal
  moves, a connect token of one upgrade. `labelled` lists the pairs of an owner,
  `revoke` stops a label in one step, `owned` checks the token of an owner, and
  `end_tokens` ends each one of before.
* `keys` (feature `keys`): the mint for keys, the proof of a key of a
  challenge, a list of keys and the members of a net. `keys::net` (feature
  `net`): the verdict of a net's document (`pod_identity::net`) on a key:
  `verdict`, `shown`, `count` and `ended`, in podssh's words. The caller
  reads the document and checks its signature.

The later phases of T-036 add the pairs, the mailbox table, the usage
counts and the server half of the window of the HTTP road (T-3367).

## `stop`: a planned stop of a middleware

The words of a planned stop on each road of a middleware's daemon: the
close `1012 relay restarting` (`CODE`, `REASON`), the whole wait
(`WAIT_MS`, 3 s), and DERP's restart frame (`derp::RECONNECT_MS`, 1 s;
`derp::TRY_MS`, 5 s). `ssh::stop` adds the grace of a reverse socket. The
documents of a middleware name the close in the tables of closes of the
ssh relay and in the text of the ts and iroh relays; the Worker has no
planned stop, and its documents do not name it.

## wasm32

The crate is in the Worker class (`docs/design.md`, section 7): the job
`wasm` of `ci.yml` builds it for `wasm32-unknown-unknown` into a module
with no import and under its budget (`scripts/wasm-class.txt`), runs its
probe under wasmtime, and runs its tests on `wasm32-wasip1`.

## Adoption map

| Consumer | Old | New |
| --- | --- | --- |
| podssh | `crates/podssh-relay/src/serve/tokens.rs`: the forward token (base64url MAC over `ephm1.EXPIRY.forward` under a key of each run) | `pod_relay_core::token::{mint, verify}` with one secret file for each scope; `once1` and `c1` stay in podssh until question 3 of the reply to GitHub #312 has an answer |
| podssh | `crates/podssh-relay/src/serve/`: `surface.rs`, `brake.rs`, `slots.rs`, `ranges.rs`, the pure parts of `policy.rs`, `routes.rs`, `absolute.rs` and `forward_asked.rs` | `pod_relay_core::ssh`, through `pod-relay-serve` (T-036) |
| The Workers (JavaScript, TypeScript, Rust) | their own token code (the iroh Worker's `token.rs`) | a Rust Worker: `pod_relay_core::token::plain::{mac_hex, issue, verify, from_request}`; another Worker: a check of its code against the asset `pod-relay-core-tokens.json` of a release (`vectors/tokens.json` of the tag); later the Wasm build of this crate (T-3112) |
| The Workers | `shared/middlewares.js` (the ssh Worker; the ts Worker vendors it; the iroh Worker ports it) | a Rust Worker: `pod_relay_core::middleware`; another Worker: a check of its code against the asset `pod-relay-core-middlewares.json` of a release |
| podssh | `crates/podssh-probe/facts/relay-limits.toml` and `relay-facts.toml`, written by hand; `scripts/check-relay-limits.py` | the asset `pod-relay-core-relay-facts.json` of a release (the parts in the table of `contract`), or `pod_relay_core::contract::ssh` in the code |
| The Workers | the limits of `/relays.json` and the `MIDDLEWARES` list in each config | `relays.NAME.contract.limits` and `relays.NAME.deployment.middlewares` of the asset `pod-relay-core-relay-facts.json` |
| podssh | `crates/podssh-relay/src/serve/spec_doc.rs`: `/llms.txt` and `/llms-full.txt` of the role, from the role's constants | `pod_relay_core::docs::files` with the `Host` of the request and the role's `Live` (the roads that are on, the UDP ports, who mints) |
| The Workers | their own `/llms.txt` and `/llms-full.txt`, written by hand in each repository | a Rust Worker: `pod_relay_core::docs::files` with its plan of the middlewares; another Worker: the Wasm build of this crate (T-3112) |
