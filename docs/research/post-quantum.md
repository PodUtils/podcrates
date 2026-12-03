# The post-quantum inventory of podcrates

This document lists each key exchange, each signature and each symmetric
suite of each crate of podcrates, with its state against an attacker who
records the traffic now and breaks the classical keys later ("harvest now,
decrypt later"). The plan is T-1977 (PodUtils/podcrates#294); each row
names the entry that changes it.

The reading is of `main` at `dd92d30` (2026-12-03): the sources of
`crates/`, `Cargo.lock`, the Cargo files of the consumers through the forge
mirror, and crates.io through the fetch mirror. The check of T-2103 makes
this list the reference: a new key exchange that is not in table 1 fails.

## The states

| State | Meaning |
| --- | --- |
| `hybrid` | A post-quantum part (ML-KEM, ML-DSA, SLH-DSA) and a classical part. It holds when one of the two holds. |
| `classical` | X25519, ECDH, Ed25519, ECDSA, RSA, SRP or SPAKE2 alone. A quantum computer breaks it. |
| `classical, external` | The protocol of a third party sets the algorithm. The data of PodUtils must go inside `pod-e2e` (T-2117). |
| `classical, probe` | The exchange carries no secret data (a probe or a test). |
| `symmetric` | No public key. A 256-bit key keeps 128 bits against Grover's search; a 128-bit key keeps 64 bits. |

## 1. Key exchanges

| Crate | File | Mechanism | State | Entry |
| --- | --- | --- | --- | --- |
| `pod-tls` | `crates/pod-tls/src/crypto/hybrid.rs`, `crates/pod-tls/src/crypto/kx.rs`, `crates/pod-tls/src/crypto/suites.rs` | The pure provider: X25519MLKEM768 (ml-kem 0.3.4 and x25519-dalek), X25519, secp256r1, secp384r1, in this order (`ALL_KX_GROUPS`). The first hello holds the hybrid share and the X25519 share; a server that does not know the hybrid group takes X25519. | hybrid when the server has it | T-2100 (done), T-2121 |
| `pod-tls` | `crates/pod-tls/src/store.rs`, `crates/pod-tls/src/groups.rs` | The group that a server took is kept for 30 days and offered first on the next run. A hint of the classical part of a first hybrid group (X25519) is not given; the file header is `pod-tls groups 2`, and a file of version 1 reads as empty. | hybrid when the server has it | T-2101 (done) |
| `pod-tls` | the configurations of the crate on the caller's provider | The groups of the caller's provider. rustls 0.23.46 has `X25519MLKEM768` only in its aws-lc-rs provider; its ring provider has X25519, secp256r1 and secp384r1. `pod_tls::crypto::hybrid_first` (feature `hybrid`) puts X25519MLKEM768 first in any provider. | classical with ring alone; hybrid when the consumer calls `hybrid_first` and the server has the group | T-2101 (done); the consumers (T-2108) |
| `pod-tls` | `crates/pod-tls/src/crypto/hpke.rs` | The HPKE of Encrypted Client Hello: DHKEM(X25519, HKDF-SHA256). The server's ECH configuration selects the KEM. | classical, external | T-2122 |
| `pod-tls` | `crates/pod-tls/src/crypto/tls12.rs` | TLS 1.2 suites (ECDHE). TLS 1.2 has no hybrid group; `pod_tls::groups::Taken` names a TLS 1.2 connection "classical". | classical | T-2101 (done) |
| `pod-quic`, `pod-cloudflare`, `pod-relay` (QUIC road) | `crates/pod-quic/src/lib.rs` | QUIC on noq with rustls and the caller's provider (`crates/pod-tls/src/crypto/quic.rs` for the pure provider). | classical | T-2102 |
| `pod-iroh` | `crates/pod-iroh/src/endpoint.rs` | iroh QUIC between Ed25519 keys, with the caller's provider. | classical | T-2100, T-2101, T-2102 |
| `pod-e2e` | `crates/pod-e2e/src/lib.rs`, `crates/pod-e2e/src/handshake.rs` | `Noise_XX_25519_ChaChaPoly_SHA256` through snow 0.10.3, wire `podssh-e2e/1`. | classical | T-2104 |
| `pod-identity` | `crates/pod-identity/src/lib.rs` | The static X25519 key of Noise, derived from the seed by HKDF. | classical | T-2104, T-2109 |
| `pod-session` | `crates/pod-session/src/secret.rs` | The resume secret: an ephemeral X25519 exchange through HKDF-SHA256. | classical | T-2105 |
| `pod-wg` | `crates/pod-wg/src/handshake.rs` | WireGuard `Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s`; `Keys::preshared` is static or absent. | classical (WARP: classical, external) | T-2107 |
| `pod-wormhole`, `pod-relay` (code pairing) | `crates/pod-wormhole/src/wormhole.rs`, `crates/pod-relay/src/code/mod.rs` | SPAKE2 over the Ed25519 group from the short code, then XSalsa20-Poly1305 phases. The phases of the code pairing carry the operator's part of a pair. | classical | T-2106 |
| `pod-derp` | `crates/pod-derp/src/key.rs` | NaCl `crypto_box` (X25519) of the client info to the DERP server. | classical, external | T-2117 |
| `pod-tor` | `crates/pod-tor/src/onion.rs` | Arti: ntor (Curve25519) circuits and the x25519 keys of restricted discovery. | classical, external | T-2117 |
| `pod-gsr` | `crates/pod-gsr/src/lib.rs` | TLS-SRP of gsocket through OpenSSL. | classical, external | T-2117 |
| `pod-devtunnel` | `crates/pod-devtunnel/src/ssh.rs` | russh 0.65.4 with `Preferred::DEFAULT`: `mlkem768x25519-sha256` first, then curve25519-sha256. The server selects. | hybrid when the server has it | T-2119, T-2117 |
| `pod-services-watch` | `crates/pod-services-watch/src/ssh.rs` | A KEXINIT with curve25519-sha256 alone, to read the host key of a server. No data. | classical, probe | none |
| `pod-services-watch` | `crates/pod-services-watch/src/forward.rs` | russh 0.65.4 with `Preferred::DEFAULT`. | hybrid when the server has it | T-2119 |
| `pod-egress` | `crates/pod-egress/src/lib.rs` | The roads of other products (Shadowsocks, VMess, VLESS, Trojan, wstunnel, meek, WebTunnel, Wisp): their TLS is the caller's provider; their own formats have no key exchange or a fixed key. | classical, external | T-2117 |
| `pod-transit`, `pod-piping`, `pod-link` carriers | `crates/pod-transit/src/token.rs` | A relay that copies bytes; the TLS of the carrier is the caller's provider. | classical (TLS) | T-2100, T-2117 |

## 2. Signatures

| Crate | Mechanism | Where it is used | State | Entry |
| --- | --- | --- | --- | --- |
| `pod-identity` | Ed25519 (ed25519-dalek 2.2) from a 32-byte seed; SHA256 fingerprints | each end of a road, the allowlists and the pins | classical | T-2109 |
| `pod-e2e` | Ed25519 binding proof of the Noise static key | each handshake | classical | T-2110 |
| `pod-relay` | OpenSSH user certificates (`ssh-ed25519-cert-v01@openssh.com`), ECDSA P-256 and RSA CAs (features `grant-ecdsa`, `grant-rsa`), bearers (`pod-bearer/1`) | grants used once, bearers | classical; OpenSSH has no ML-DSA certificate type | T-2111 |
| `pod-tls` (`peer`) | TLS 1.3 with self-signed certificates of pinned Ed25519 keys | `pod-link`, the mutual TLS roads | classical | T-2115 |
| `pod-tls` (`server`) | A P-256 server key, signed with `p256` | a server of a consumer | classical, external (WebPKI) | T-2123 |
| `pod-tls` (`crypto/sign.rs`) | The check of ECDSA P-256 and P-384, Ed25519 and RSA (feature `rsa`) signatures of a chain | each client | classical, external (WebPKI) | none (follows the CAs) |
| `pod-cover` | Ed25519 delegated credential (`credential.rs`), HMAC switch proof | the cover listener | classical | T-2115 |
| `pod-offline` | Ed25519 announcements, bundles, eight-word pairing, replication log | hosts with no network | classical | T-2116 |
| `pod-release` | Sigstore: Fulcio X.509 ECDSA, Rekor ECDSA or Ed25519, RFC 3161 TSA, over `SHA256SUMS` | the self-update and the checks of each consumer | classical, external | T-2112, T-2113 |
| `pod-tpm` | ECDSA P-256 under `TPM2_PolicyPCR` or `TPM2_PolicyAuthorize`; no `Unseal` (call C931) | node keys | classical, external (TPM) | T-2118 |
| `pod-acme`, `pod-broker`, `pod-lab`, `pod-opentunnel` | P-256 keys and certificates (`p256`, `rcgen`) | ACME, the MITM CA of the broker, test labs | classical, external (WebPKI, guest trust stores) | T-2123 |
| `pod-warp` | P-256 device key | the WARP API of Cloudflare | classical, external | none |
| `pod-wormhole` (`nostr`) | BIP-340 Schnorr over secp256k1 (`k256`) | Nostr events of the rendezvous | classical, external | T-2117 |

## 3. Symmetric suites, hashes and MACs

| Crate | Suites | State | Entry |
| --- | --- | --- | --- |
| `pod-tls` | TLS 1.3: `TLS13_AES_256_GCM_SHA384`, then `TLS13_AES_128_GCM_SHA256`; no `TLS13_CHACHA20_POLY1305_SHA256`. TLS 1.2: ECDHE with AES-256-GCM, AES-128-GCM, ChaCha20-Poly1305. | symmetric; 256-bit first | T-2114 |
| `pod-tls` (QUIC) | AES-128-GCM and AES-256-GCM packet keys, AES header protection; no ChaCha20 header protection (`crates/pod-tls/src/crypto/quic.rs`) | symmetric | T-2114 |
| `pod-tls` (ECH) | HPKE AEAD AES-128-GCM first, then ChaCha20-Poly1305 | symmetric; 128-bit first | T-2122 |
| `pod-e2e` | ChaCha20-Poly1305 or AES-256-GCM records, HKDF-SHA256 exporter | symmetric, 256-bit | none |
| `pod-session` | HMAC-SHA256 resume proofs | symmetric | none |
| `pod-wg` | ChaCha20-Poly1305 (ring, call C8), XChaCha20-Poly1305 cookies, BLAKE2s | symmetric, 256-bit | T-2120 (ring) |
| `pod-wormhole`, `pod-derp` | XSalsa20-Poly1305 | symmetric, 256-bit | none |
| `pod-quic`, `pod-relay`, `pod-cover`, `pod-transit`, `pod-piping`, `pod-link` | HMAC-SHA256 keys, tokens and paths; SigV4 | symmetric | none |
| `pod-egress` | Shadowsocks AEAD and 2022 (AES-128/256-GCM, ChaCha20-Poly1305, BLAKE3), VMess (MD5, AES-128) | symmetric, external | none |
| `pod-turn` | STUN MESSAGE-INTEGRITY (HMAC-SHA1, HMAC-SHA256), long-term keys of MD5 and SHA-256 | symmetric, external | none |

## 4. The dependencies

| Crate | In `Cargo.lock` | On crates.io (2026-12-03) | Note |
| --- | --- | --- | --- |
| `ml-kem` | 0.3.4, only through russh 0.65.4 | 0.3.4 | Apache-2.0 OR MIT, pure Rust |
| `ml-dsa` | absent | 0.1.2 | Apache-2.0 OR MIT |
| `slh-dsa` | absent | 0.1.0 stable; 0.2.0-rc.5 | no stable 0.2 |
| `x-wing` | absent | 0.1.1 | Apache-2.0 OR MIT |
| `age` | absent | 0.13.0 | MIT OR Apache-2.0 |
| `hpke` | absent | 0.15.2 | MIT/Apache-2.0 |
| `snow` | 0.10.3, only through `pod-e2e` | 0.10.3 | its post-quantum part is Kyber1024 through `pqcrypto-kyber` (C, feature `use-pqcrypto-kyber1024`); no ML-KEM |
| `rustls` | 0.23.46 | | `NamedGroup::X25519MLKEM768` (0x11ec) and `secp256r1MLKEM768` (0x11eb) exist; the trait `ActiveKeyExchange::hybrid_component` shares the X25519 share |
| `ring` | 0.17.14 | | no ML-KEM |

`deny.toml` names fourteen targets of the consumers (eight Linux musl, two
Linux gnu, two macOS, two Windows). The pure crates above need no C
compiler. aws-lc-sys is unproven on i686, arm,
loongarch64 and powerpc64le musl (`docs/design.md`, section 7).

## 5. The consumers

| Repository | TLS provider (its `Cargo.toml`) | Other |
| --- | --- | --- |
| podnet | rustls with the feature `ring`; `pod-tls` v0.87.0 with `ech` | `pod-wg` on ring; russh with ring |
| podvm | rustls with the features `std`, `ring`, `tls12` | `pod-relay` (blocking), `pod-broker` |
| podrunner | `ring` 0.17 | RS256 JWT of the GitHub App; Ed25519 pin lists |
| podssh | rustls with no provider; `pod-tls` with `pure` | russh vendored with aws-lc-rs (`mlkem768x25519-sha256` first) |
| podstat | `pod-tls` v0.87.0 with `pure` and `rsa` | |

The four ends that use ring, or the pure provider of now, offer no hybrid
group. T-2100 and T-2101 give the group; T-2108 asks each consumer to take
it.

## 6. The check (T-2103)

The check reads table 1 of this document. It fails when a source file of
`crates/` names a key exchange (`x25519_dalek`, `StaticSecret`,
`EphemeralSecret`, `NamedGroup::`, `Noise_`, `crypto_box`, `spake2`,
`ecdh`, `KEX_ECDH`, `DHKEM`) and is not in table 1, or when a crate gets a
new dependency of a key exchange (`x25519-dalek`, `crypto_box`, `spake2`,
`snow`, the feature `ecdh` of `p256` or `p384`) and is not in table 1. A
row with the state `classical` names an entry that is not done.

## 7. Not read

- Each call of `rustls::crypto::ring::default_provider()` in podnet, podvm
  and podrunner: only their Cargo files.
- The answer of a server to a hybrid offer after a kept X25519 hint
  (T-2101 measures it).
- The size of a QUIC Initial with a hybrid share through noq (T-2102).
- OpenSSH releases after 10.2 for an ML-DSA certificate type.
