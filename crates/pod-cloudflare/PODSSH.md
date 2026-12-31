# Podssh adoption at v1.1.0-beta.4

Use the host's TLS context, resolver, proxy dial and event sink. Set
`host.settings.words.name` to `"podssh"` and set
`host.settings.client_version` to `podssh/VERSION` with the version of the binary. The command
keeps its key checks, target checks, stop signal and one line on stdout.

```rust
use pod_cloudflare::ingress::{Custom, Ingress, Service};
use pod_cloudflare::tunnel::{QuickConfig, start_quick};
use std::sync::Arc;

host.services = dispatch;
let service = Service::Custom(Custom { name: "node".into(), value: Arc::new(()) });
let mut config = QuickConfig::new(Ingress::new().catch_all(service));
config.connections = 2;
config.warp_first = warp_first;
config.user_agent.clone_from(&host.settings.client_version);
config.issued = handed;
let handle = start_quick(Arc::new(host), config).await?;
let url = handle.issued().url();
let mut state = handle.state();
```

Here `dispatch` implements `ServiceDispatch`. Set `handed` to
`None` for a fresh name. For a process handoff, pass the decoded
`Some(QuickTunnel)`. A successful return means the first registration
completed. Print `url`, publish the node record and notify the detached
parent at this point. Use `handle.hostname()` for the bare name.
The second connection registers in the background. For podnet, use
`QuickConfig::new(ingress)` with its default of one connection. Set
`QuickConfig::service_url` to select the API for a test or a private service.

Read `state.borrow_and_update()` on entry and after each
`state.changed().await`. Drop the borrow before the next await. Entries
are in base-connection order. Report online while any entry is
`QuickState::Online { leg, location }`. Report connecting when the last
online slot goes down. Use the supplied cause. A terminal
`QuickState::Ended { class, cause }` on slot zero ends the node.
On a stop signal, call `handle.shutdown().await`. During startup, select
on the stop signal and `start_quick`. Cancellation drops the start future.

## Files and calls

Paths in the first column are relative to `crates/podssh-relay/src/quick/`
unless the row names the CLI. Each list of stems denotes the corresponding
`.rs` files.

| Files to remove or adapt | Replacement |
| --- | --- |
| Remove `api`, `keep`, `roads` and CLI `src/node_quick_roads.rs` from the node path | `start_quick(Arc::new(host), config).await?`. It performs the POST, discovery, registration, race, reconnect and unregistration. A caller that needs the issued name to construct an origin can first call `quicktunnel::provision_node(&host, &config.service_url, &config.user_agent).await?`, then set `config.issued = Some(tunnel)`. Passing the issued tunnel prevents a second provisioning call in `start_quick`. |
| Remove `capnp`, `capnp_cap`, `capnp_list`, `configuration`, `connect`, `control`, `goaway`, `h2_stream`, `headers`, `origin_h2`, `origin_quic`, `origin_stream`, `quic_serve`, `register`, `rpc`, `rpc_stream`, `serve`, `settings` from the edge implementation | The start call owns both wire protocols. In the consumer's `dispatch.serve`, route the role's paths first. For an in-process HTTP service call `proxy::forward_connected(Box::new(origin.connect(visitor_ip)), &options, request, reader, writer, &metrics).await`. Read `visitor_ip` with `proxy::header_value(request, "cf-connecting-ip").and_then(|v| v.trim().parse().ok())`. For the other paths call `ws::serve_visitor(request, reader, writer, visit, &metrics).await`. Pass the existing authenticated session handler as `visit`. Plain requests on those paths get 404. |
| Remove the node's use of `edge`, `edge_relay`, `edge_warp`, `probe`, `quic` | The host supplies `Host::dial`, optional `Host::warp` and optional `Host::relay`. Port the separate doctor calls before deleting these files. For a probe without a registration, call `edge_discovery::discover(&host, cloudflare::IpVersionFilter::Auto).await?`, take the ordered socket addresses, then call `pod_quic::probe::probe(&addrs, pod_quic::probe::WAIT).await` or `pod_quic::connect::handshake(&addrs, cloudflare::quic_sni(), cloudflare::quic::tls_config(&host.tls)?, &Default::default()).await`. The relay and WARP doctor checks use their host adapters. |
| Remove `stand_in` after migrating process tests | Enable feature `standin`. Use `standin::Standin::start_quic()?` or `standin::Standin::start()`. Give the binary its API URL, pinned edge and CA file. Keep the CLI tests for readiness, stdout, admission and signals. |
| Replace `api_tests`, `capnp_tests`, `connect_tests`, `control_tests`, `rpc_tests`, `rpc_stream_tests` when the corresponding private modules leave | Run the protocol, API, stand-in, transfer and visitor tests of this crate. Keep consumer acceptance tests. Retarget or retire podssh's fuzz targets `capnp_message`, `quick_connect_request` and `quick_control` along with their imports. |
| Adapt `token`, `mod` and `cloudflared-pin.txt` | Route named tunnels through `Tunnel::token(host, token)?.ingress(ingress).build()?.start().await?`. Use `cloudflare::speaks()` and the cloudflared facts of `pod-services`. Remove the old exports and pin when the last caller moves. |
| Keep the shared parts of `origin`, `origin_tests`, `visitor`, `chunks`, `funnel`, `funnel_tests` for their other users | The hostc and SSH HTTP bridges, localtunnel, OpenTunnel funnel and relay role use these types outside the quick edge. A funnel with an HTTP target can give `Ingress::new().catch_all(Service::Http(origin_url))` to `QuickConfig::new`. A program-backed origin can use `forward_connected` with its own dial. |
| Adapt CLI `node_quick.rs`, `node_tunnel_road.rs`, `funnel.rs`, `node_quick_kept.rs` and `node_health.rs` | Replace `api::request` and `keep::keep` with the start call. Keep the process handoff format. Write the UUID bytes, hostname, account tag and `handle.issued().secret_bytes()?` into its existing private handoff. On read, construct `QuickTunnel` with a UUID string and a standard-base64 secret. Use `node_health::tell` with the watch state. Keep `node_quick_gone::unreached`, application-specific exit codes and the retry with a fresh name after refusal of a handed-off tunnel. |

## Timing, failures and limits

* Provisioning allows 15 s per request and a default 300 s budget. A 429 or
  5xx uses Retry-After in seconds or HTTP-date form, otherwise the shared
  jittered relay backoff. The minimum wait is 1 s. A long wait reports the
  HTTP status, service detail, seconds, GMT time, budget and when to run
  again. A valid name one label too deep starts a new POST within the budget.
  Three issued names end this retry. A handoff never requests a new name.
  `quicktunnel::retry_of(&failure)` gives the fields. Use exit 75 for
  a temporary service limit. A transport failure or another 4xx ends the POST.
* The UDP probe waits 300 ms. The first successful registration wins.
  The next leg starts on failure or after 2 s. Each new race discovers the
  edge again and prefers the last winner. The node reports the registration
  location, transport, race time and discovery time. An ordinary loss waits
  1 s. Repeated failures double the wait to 30 s. A retryable registration
  refusal uses the edge wait clamped to 1 through 30 s. An initial race
  that reached no registration service can end immediately. For a reached
  service, ordinary first-slot failures have a 25 s retry bound, checked
  between races. An explicit temporary refusal can extend the wait. A
  permanent edge refusal ends the current race at once. A permanent primary refusal ends the node. A secondary refusal ends that slot.
* HTTP/2 uses the existing 30 s PING interval and 30 s reply timeout.
  An HTTP/2 drain can start a replacement under the alternate index
  (0/2 or 1/3). The old connection has up to 90 s to drain. Shutdown
  requests unregistration with a 5 s grace and allows 2 s for transport
  close. A permanent registration refusal includes the edge cause.
* The shared edge client uses the crate's pinned wire version, DNS discovery
  and trust configuration. It tries up to five ordered addresses. Its QUIC
  handshake and idle limits are 10 s and 30 s. The tagged podssh uses 5 s
  for each. The shared limits allow a slow region to answer while HTTP/2
  can already win. Its WARP adapter supplies a QUIC endpoint. Podssh's
  HTTP/2-over-WARP adapter needs a consumer change for this interface.
  The shared HTTP/2 receive window is 1 MiB per stream instead of the
  tagged node's 64 KiB. This retains the edge client's flow control for
  large transfers. Its HTTP/2 configuration push reader retains its 64 KiB
  limit and 30 s deadline. Podssh used 1 MiB and 10 s. The new QUIC RPC
  handler acknowledges the version and discards the remote rules.
* The shared origin reader caps a response head at 32 KiB. Podssh's
  relay role has its own 32 KiB request-body cap, 30 s body deadline,
  60 s answer/read deadline and 10 s end deadline. Keep those checks in
  the role adapter. They are application policy, and a funnel accepts
  streamed uploads. `forward_connected` alone does not enforce them.
  The quick API uses the crate's existing credential type. Debug output
  hides its secret. Podssh's private handoff buffer still needs its own
  zeroization. The crate gives no memory-wipe guarantee for its strings.
* Podssh owns strict-ECH notices, publication, health files, the CLI
  prefix on diagnostic lines, signals and process exit. Use
  `Host::report` for human-readable events and the watch state for
  decisions. Initial readiness requires a successful registration.
