# pod-relay-core

The sans-IO core of the three relays of PodUtils (the ruling "Relays",
GitHub #312; calls C1681 to C1684): the ssh relay, the Tailscale DERP relay
and the iroh relay. The daemon `pod-relay-serve`, each middleware and each
Worker link this crate, so that each one takes the same tokens and the same
facts.

New code. No source. The form of the token is the operator's spec of
GitHub #312.

## Rules

* No tokio, no clock and no randomness of its own. The caller gives the
  time (`now_ms`, milliseconds since the epoch) and each secret.
* No variable of the environment, no global, no output.
* `#![forbid(unsafe_code)]`. The dependencies are `hmac`, `sha2` and
  `zeroize`, pure Rust.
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
  The relay takes a token while `now < EXPIRY <= now + 72 h`. The MAC is
  compared with each secret in constant time.
* `mac(secret, exp_ms, scope)`: the MAC alone.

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
| `too-far` | the expiry of the token is more than 72 hours after now |
| `no-secret` | the relay has no secret for the scope of the token |
| `mac` | the MAC of the token is not correct |

### The vectors

`vectors/tokens.json` holds the two vectors of the spec and the edges: one
ms before and at the expiry, exactly 72 hours ahead and one ms more, a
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

A secret in the file is text; its bytes are its UTF-8. Three readers check
the file: `tests/vectors.rs` here, the test `wire_vectors` of `pod-relay`,
and `scripts/check-wire-vectors.py` with Python's `hmac`. The file is part
of `docs/wire.md` (section 3, and the digest of section 8).

Each release of podcrates attaches the file as the asset
`pod-relay-core-tokens.json`, with its line in `SHA256SUMS` and in the
release index. The CI of a Worker fetches it by tag.

### wasm32

The crate is in the Worker class (`docs/design.md`, section 7): the job
`wasm` of `ci.yml` builds it for `wasm32-unknown-unknown` into a module
with no import and under its budget (`scripts/wasm-class.txt`), runs its
probe under wasmtime, and runs its tests on `wasm32-wasip1`.

## Adoption map

| Consumer | Old | New |
| --- | --- | --- |
| podssh | `crates/podssh-relay/src/serve/tokens.rs`: the forward token (base64url MAC over `ephm1.EXPIRY.forward` under a key of each run) | `pod_relay_core::token::{mint, verify}` with one secret file for each scope; `once1` and `c1` stay in podssh until question 3 of the reply to GitHub #312 has an answer |
| The Workers (JavaScript, TypeScript, Rust) | their own token code | a check of their code against the asset `pod-relay-core-tokens.json` of a release; later the Wasm build of this crate (T-3112) |
