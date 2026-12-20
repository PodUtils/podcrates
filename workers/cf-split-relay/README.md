# Cloudflare Free-Tier SQLite DO Split-HTTP + WebSocket Relay (`cf-split-relay`)

Reference Cloudflare Worker + SQLite Durable Object relay for carrying
Cloudflare WARP MASQUE (`162.159.192.0/18:443`) through strict L7 TLS-MITM
proxies, including proxies that strip `Upgrade: websocket` (such as default
Squid 6.13 `ssl_bump`) or buffer full HTTP responses (`mitmproxy`).

## Why SQLite DO + Split-HTTP Works on Workers Free Tier (`$0/mo`)

- SQLite Durable Objects (`new_sqlite_classes`) and Workers VPC (`cf1:network`
  open beta) are both available on the **Workers Free** plan.
- Each Split-HTTP `GET /s/<sid>` caps its response at `256 KiB` with an exact
  `Content-Length`, keeping Durable Object CPU time at `<= 6 ms` per request
  (under the `10 ms` Free-tier CPU cap) and delivering ~4â€“5 MiB/s sustained.
- `/relays.json` advertises `limits.max_session_bytes = 18446744073709551615`
  (`u64::MAX`) and `transports = ["split", "ws"]`, so `pod-relay` adopts
  `Limits::own` (`UNLIMITED`) with no 60 MiB session cut.

## Security Defaults

- Requires `X-Relay-Token` verified in constant time (`crypto.subtle.timingSafeEqual`
  over SHA-256 digests) against the `RELAY_TOKEN` secret binding.
- Restricts outbound targets to `162.159.192.0/18` on port `443` (WARP front
  doors) unless explicitly extended via `ALLOW_HOSTS`.
- Writes to upstream TCP sockets in `32 KiB` chunks (`workerd` #7074 safe).

## Deploy

```sh
cd workers/cf-split-relay
wrangler secret put RELAY_TOKEN
wrangler deploy
```

Note: deploying a Worker with `[[vpc_networks]]` requires the Cloudflare
`Connectivity Directory Admin` permission on your API token or OAuth login.

## Use with `pod-relay` / `podnet`

Set your relay URL and token (auto-falls back to Split-HTTP if the proxy strips
WebSockets, or append `?transport=split` to force Split-HTTP directly):

```sh
PODNET_RELAY="https://cf-split-relay.<subdomain>.workers.dev"
PODNET_RELAY_TOKEN="<your-secret>"
```
