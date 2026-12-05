//! The RFC 6455 opening handshake.
//!
//! **The token travels in the `X-Relay-Token` header and never in the URL.**
//! The relay's specification says *"URLs can appear in logs"*, and a URL is
//! the one part of a request that every proxy, every access log and every
//! `Referer` header records by default. The path that this module builds
//! therefore has no query string at all, and there is no function in this
//! module that accepts a URL containing one.
//!
//! **No subprotocol is offered.** The relay's specification says "no
//! subprotocol", and
//! `sec-websocket-protocol` is omitted from the request rather than sent empty:
//! an empty value and an absent header are different on the wire, and a relay
//! that compares strings would see the empty one.

use base64::Engine as _;
use pod_core::entropy::{Entropy, OsEntropy};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::WsError;
use crate::headers::{Extra, Zeroizing};

/// The header that carries the relay's token, and nothing else does.
pub const TOKEN_HEADER: &str = "X-Relay-Token";

/// The header that carries a lease in place of a token (`docs/wire.md`,
/// "Leases"): a short credential of one use, for one relay host, one path
/// and one window.
pub const LEASE_HEADER: &str = "X-Relay-Lease";

/// The start of each lease in its text form. A relay token never starts
/// with it, so the credential itself tells which header carries it.
pub const LEASE_PREFIX: &str = "lease1.";

/// Whether `credential` is a lease, not a relay token.
pub fn is_lease(credential: &str) -> bool {
    credential.starts_with(LEASE_PREFIX)
}

/// The header of `credential`: [`LEASE_HEADER`] for a lease, else
/// [`TOKEN_HEADER`]. Each road writes the credential under this name, so a
/// caller puts a lease where a token goes.
pub fn credential_header(credential: &str) -> &'static str {
    if is_lease(credential) { LEASE_HEADER } else { TOKEN_HEADER }
}

/// [`credential_header`] in lowercase, the form of HTTP/2.
pub fn credential_field(credential: &str) -> &'static str {
    if is_lease(credential) { "x-relay-lease" } else { "x-relay-token" }
}

/// RFC 6455 §4.1: 16 random bytes, base64-encoded. The value exists only to
/// prove the response is not a cached file, and it is checked on the way back.
pub fn generate_key() -> Result<String, WsError> {
    generate_key_from(&mut OsEntropy)
}

/// [`generate_key`] from `random`, so that a test can plant a source that fails.
pub fn generate_key_from(random: &mut dyn Entropy) -> Result<String, WsError> {
    let mut bytes = [0u8; 16];
    random.fill(&mut bytes).map_err(|e| WsError::Handshake(format!("no entropy for Sec-WebSocket-Key: {e}")))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The dialect of the reverse road of the relay, which each socket of that
/// road states in [`PROTO_HEADER`]: a relay role of the dialect compares it,
/// and a relay of the contract reads no such header.
pub const REVERSE_PROTO: i64 = 1;

/// The header in which a socket of the reverse road states its dialect.
pub const PROTO_HEADER: &str = "X-Podssh-Proto";

/// Whether `path` is a socket of the reverse road, a node's or an
/// operator's, which states its dialect; a forward session states none.
pub fn reverse_socket(path: &str) -> bool {
    path.starts_with("/v1/node/") || path.starts_with("/v1/connect/")
}

/// **The request is built as a byte string, not handed to a URL parser.**
/// There is no query string to escape, and building the request directly means
/// there is no code path in which a token could be appended to one.
pub fn build_request(host_header: &str, path: &str, token: &str, key: &str) -> Vec<u8> {
    build_request_with(host_header, path, token, key, &Extra::default()).to_vec()
}

/// [`build_request`] with the headers of the caller in `extra`, after the
/// token; in memory that is wiped, as it holds the token and the values.
pub fn build_request_with(host_header: &str, path: &str, token: &str, key: &str, extra: &Extra) -> Zeroizing<Vec<u8>> {
    request(host_header, path, Some(token), key, extra)
}

/// [`build_request_with`] with no token header: the upgrade of a probe that
/// holds no token, as a doctor sends it (PodUtils/podnet#652).
pub fn build_probe_request(host_header: &str, path: &str, key: &str, extra: &Extra) -> Zeroizing<Vec<u8>> {
    request(host_header, path, None, key, extra)
}

fn request(host_header: &str, path: &str, token: Option<&str>, key: &str, extra: &Extra) -> Zeroizing<Vec<u8>> {
    let mut req =
        Zeroizing::new(Vec::with_capacity(512 + extra.iter().map(|(n, v)| n.len() + v.len() + 4).sum::<usize>()));
    req.extend_from_slice(format!("GET {path} HTTP/1.1\r\n").as_bytes());
    req.extend_from_slice(format!("Host: {host_header}\r\n").as_bytes());
    req.extend_from_slice(b"Upgrade: websocket\r\nConnection: Upgrade\r\n");
    req.extend_from_slice(format!("Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n").as_bytes());
    // The token or the lease, in a header. See the module comment.
    if let Some(token) = token {
        for part in [credential_header(token), ": ", token, "\r\n"] {
            req.extend_from_slice(part.as_bytes());
        }
    }
    extra.write(&mut req);
    // A reverse socket's dialect, so that a relay role that reads another
    // can say so in a sentence, not in a frame that one side drops.
    if reverse_socket(path) {
        req.extend_from_slice(format!("{PROTO_HEADER}: {REVERSE_PROTO}\r\n").as_bytes());
    }
    // **No `Sec-WebSocket-Protocol` line.** See the module comment.
    req.extend_from_slice(b"\r\n");
    req
}

/// **`Sec-WebSocket-Accept` is `base64(SHA1(key + GUID))`.** RFC 6455 §4.2.2
/// step 5.4. It is the one place a SHA-1 is *required* in modern TLS, and it
/// is not a security decision — it proves the response came from a server that
/// read the request rather than from a cache.
///
/// **`sha2` has no SHA-1.** Implementing the compression function here is
/// twenty lines, and the alternative — pulling a crate in for a value that
/// RFC 6455 fixes as a constant operation — is worse than writing it, because
/// the function is fully determined by the RFC and can be asserted against the
/// worked example in §1.3.
pub fn accept_key(client_key: &str) -> String {
    const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    let mut input = String::with_capacity(client_key.len() + GUID.len());
    input.push_str(client_key);
    input.push_str(GUID);
    base64::engine::general_purpose::STANDARD.encode(sha1(input.as_bytes()))
}

/// **A SHA-1 that is only ever used for `accept_key`.** It is named for what
/// it is so that no other caller can reach it by accident.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    let bit_len = (data.len() as u64).wrapping_mul(8);

    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// **Bounded, because a peer that never sends `\r\n\r\n` must not hang the
/// client.** RFC 6455 §4.2.1 caps the handshake response; anything larger is a
/// protocol violation rather than a slow network.
const MAX_HANDSHAKE_RESPONSE: usize = 16 * 1024;

/// Read the response and check the status, the `Upgrade`, and the `Accept`.
///
/// **Returns the bytes that arrived behind the header terminator.** The read
/// is not line-oriented and a server may write the `101` and its first frame in
/// one segment: the relay dials the target *before* the upgrade, so the target's
/// first bytes can be sitting in the same read. A function that returned
/// `Result<(), _>` dropped them — the frame parser then starts mid-frame and
/// every later frame is garbage.
pub async fn read_response<S>(stream: &mut S, expected_key: &str) -> Result<Vec<u8>, WsError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Err(WsError::Upgrade {
                status: 0,
                why: "the relay closed the connection before completing the upgrade".into(),
            });
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = find_header_end(&buf) {
            let head = String::from_utf8_lossy(&buf[..end]).to_string();
            check_response(&head, expected_key)?;
            return Ok(buf.split_off(end));
        }
        if buf.len() > MAX_HANDSHAKE_RESPONSE {
            return Err(WsError::Upgrade {
                status: 0,
                why: format!("no header terminator within {MAX_HANDSHAKE_RESPONSE} bytes"),
            });
        }
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

/// **Every check below is one whose absence the relay can observe.**
///
/// **The `426` and `403` distinction is load-bearing.** The TLS connector's
/// measurements record that a verifier measured a valid token with no upgrade
/// returning `426` while the same path with no token returned `403` — so
/// authentication is checked *before* the upgrade, and the two failures are
/// distinguishable. That is only true if the status is reported rather than
/// collapsed into "upgrade failed".
pub fn check_response(head: &str, expected_key: &str) -> Result<(), WsError> {
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let mut parts = status_line.split_whitespace();
    let _version = parts.next();
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| WsError::Upgrade { status: 0, why: format!("no status code in {status_line:?}") })?;

    if status != 101 {
        // The peer's text goes to the user's terminal (the fuzz target
        // `ws_upgrade` found an ESC kept here).
        return Err(WsError::Upgrade { status, why: pod_core::text::one_line(head) });
    }

    let mut upgrade_ok = false;
    let mut accept: Option<String> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        match name.as_str() {
            "upgrade" if value.eq_ignore_ascii_case("websocket") => upgrade_ok = true,
            "sec-websocket-accept" => accept = Some(value.to_string()),
            _ => {}
        }
    }
    if !upgrade_ok {
        return Err(WsError::Upgrade { status, why: "101 without Upgrade: websocket".into() });
    }
    // **The accept value is compared, not merely present.** Checking that
    // the header exists proves nothing: any cache can echo it.
    let expected = accept_key(expected_key);
    // Either way, what answered did not read this request's key: not the
    // relay, and a way out is a road that this hop does not answer.
    let stranger = "so something between answered in the relay's place";
    match accept {
        Some(v) if v == expected => Ok(()),
        Some(v) => Err(WsError::Upgrade {
            status,
            why: format!("Sec-WebSocket-Accept was {v:?}, expected {expected:?}, {stranger}"),
        }),
        None => Err(WsError::Upgrade { status, why: format!("101 without Sec-WebSocket-Accept, {stranger}") }),
    }
}

/// The subprotocol of a 101 against the one that its request offered (RFC
/// 6455 section 4.1): the 101 names the one offered, or none when none was
/// offered. A 101 that names none in place of the one offered, another
/// one, or two, is refused: the two ends would speak two protocols.
pub fn check_chosen_protocol(head: &str, offered: Option<&str>) -> Result<(), WsError> {
    let chosen: Vec<&str> = head
        .split("\r\n")
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.trim().eq_ignore_ascii_case("sec-websocket-protocol"))
        .map(|(_, value)| value.trim())
        .collect();
    let why = match (offered, chosen.as_slice()) {
        (None, []) => return Ok(()),
        (Some(offered), [one]) if *one == offered => return Ok(()),
        (Some(offered), []) => format!("the 101 named no subprotocol; this end speaks {offered:?} alone"),
        (_, chosen) => format!(
            "the 101 named the subprotocol {}, which this end did not offer",
            pod_core::text::one_line(&chosen.join(", "))
        ),
    };
    Err(WsError::Upgrade { status: 101, why })
}

/// **Write the request and read the response, in that order.** Split so a
/// test can drive `check_response` without a socket.
///
/// The second value is what arrived after the header terminator, and the
/// caller must feed it into the frame reader before its first socket read.
pub async fn handshake<S>(
    stream: &mut S,
    host_header: &str,
    path: &str,
    token: &str,
) -> Result<([u8; 4], Vec<u8>), WsError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let key = generate_key()?;
    let request = build_request(host_header, path, token, &key);
    stream.write_all(&request).await?;
    stream.flush().await?;
    let pending = read_response(stream, &key).await?;
    Ok((masking_key()?, pending))
}

/// **A fresh key per frame, from the OS.** RFC 6455 §5.3 requires a key per
/// frame, not per connection.
///
/// **It is a `Result`, not a panic.** There is no "send it unmasked"
/// fallback — RFC 6455 §5.3 is a MUST and a client with no entropy cannot
/// speak the protocol — but a client that cannot get entropy is a *runtime
/// error to report*, and a panic here would take down a session over a
/// condition the caller could have diagnosed. This is the same rule as the
/// third plant: a clean error, never a panic.
pub fn masking_key() -> Result<[u8; 4], WsError> {
    masking_key_from(&mut OsEntropy)
}

/// [`masking_key`] from `random`, so that a test can plant a source that fails.
pub fn masking_key_from(random: &mut dyn Entropy) -> Result<[u8; 4], WsError> {
    let mut key = [0u8; 4];
    random.fill(&mut key).map_err(|e| WsError::Frame(format!("no OS entropy for a masking key: {e}")))?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A probe's upgrade holds no token header and is the request of a
    /// session in each other line (PodUtils/podnet#652).
    #[test]
    fn a_probe_request_holds_no_token() {
        let extra = Extra::default();
        let probe = build_probe_request("relay.example", "/connect/a/22", "a2V5", &extra);
        let text = String::from_utf8(probe.to_vec()).unwrap();
        assert!(!text.contains(TOKEN_HEADER), "{text}");
        let session = String::from_utf8(build_request("relay.example", "/connect/a/22", "tok", "a2V5")).unwrap();
        assert_eq!(session.replace("X-Relay-Token: tok\r\n", ""), text);
    }

    /// A lease goes in its own header, in the place of the token, and the
    /// request holds no token header (T-111).
    #[test]
    fn a_lease_goes_in_its_own_header_in_place_of_the_token() {
        let lease = "lease1.bWFkZS11cA";
        let asked = String::from_utf8(build_request("r:443", "/connect/a/22", lease, "k")).unwrap();
        assert!(asked.contains(&format!("\r\nX-Relay-Lease: {lease}\r\n")), "{asked}");
        assert!(!asked.contains(TOKEN_HEADER), "{asked}");
        let token = String::from_utf8(build_request("r:443", "/connect/a/22", "ephm1.1.forward.m", "k")).unwrap();
        assert!(!token.contains(LEASE_HEADER), "{token}");
        assert_eq!((credential_field(lease), credential_field("tok")), ("x-relay-lease", "x-relay-token"));
    }

    fn request(path: &str) -> String {
        String::from_utf8(build_request("relay.example:443", path, "tok", "k")).expect("ASCII")
    }

    /// A node's and an operator's socket state their dialect, once;
    /// a forward session states none, as no relay of the contract reads it.
    #[test]
    fn a_reverse_socket_states_its_dialect_and_a_forward_one_none() {
        for path in ["/v1/node/podssh-p-0123", "/v1/connect/podssh-p-0123"] {
            let asked = request(path);
            assert_eq!(asked.matches("X-Podssh-Proto: 1\r\n").count(), 1, "{asked}");
            assert!(asked.ends_with("\r\n\r\n"), "{asked}");
        }
        for path in ["/connect/example.org/22", "/v1/status/podssh-p-0123", "/v1/nodes/x", "/x"] {
            assert!(!request(path).to_ascii_lowercase().contains("x-podssh-proto"), "{path}");
        }
    }

    /// The caller's headers go after the token, once each, in its order;
    /// with none, the request is the one of [`build_request`].
    #[test]
    fn the_caller_s_headers_follow_the_token() {
        let made_up = |v: &str| Zeroizing::new(v.to_string());
        let extra =
            Extra::checked(vec![("CF-Access-Client-Id", made_up("id")), ("CF-Access-Client-Secret", made_up("s"))])
                .unwrap();
        let asked = build_request_with("r:443", "/v1/node/podssh-p-0123", "tok", "k", &extra);
        let asked = String::from_utf8(asked.to_vec()).unwrap();
        let tail =
            "X-Relay-Token: tok\r\nCF-Access-Client-Id: id\r\nCF-Access-Client-Secret: s\r\nX-Podssh-Proto: 1\r\n\r\n";
        assert!(asked.ends_with(tail), "{asked}");
        let plain = build_request_with("r:443", "/x", "tok", "k", &Extra::default());
        assert_eq!(plain.to_vec(), build_request("r:443", "/x", "tok", "k"));
    }

    /// A 101 names the subprotocol that its request offered, or none when
    /// none was offered; else it is refused.
    #[test]
    fn a_101_names_the_subprotocol_that_was_offered_or_none() {
        let head = |extra: &str| format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n{extra}\r\n");
        assert!(check_chosen_protocol(&head(""), None).is_ok());
        assert!(check_chosen_protocol(&head("Sec-WebSocket-Protocol: podnet/1\r\n"), Some("podnet/1")).is_ok());
        assert!(check_chosen_protocol(&head("sec-websocket-protocol:  podnet/1 \r\n"), Some("podnet/1")).is_ok());
        for (extra, offered) in [
            ("", Some("podnet/1")),
            ("Sec-WebSocket-Protocol: chat\r\n", Some("podnet/1")),
            ("Sec-WebSocket-Protocol: PODNET/1\r\n", Some("podnet/1")),
            ("Sec-WebSocket-Protocol: podnet/1\r\n", None),
            ("Sec-WebSocket-Protocol: podnet/1\r\nSec-WebSocket-Protocol: podnet/1\r\n", Some("podnet/1")),
        ] {
            let e = check_chosen_protocol(&head(extra), offered).unwrap_err();
            assert!(matches!(e, WsError::Upgrade { status: 101, .. }), "{extra:?} {offered:?}: {e}");
        }
        let e = check_chosen_protocol(&head("Sec-WebSocket-Protocol: \x1b[2Jx\r\n"), None).unwrap_err();
        assert!(!e.to_string().contains('\x1b'), "the peer's text is cleaned: {e}");
    }
}
