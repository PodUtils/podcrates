//! HTTP/2 at a middleware's TLS listener (RFC 9113, RFC 8441), for a client
//! that chose `h2` by ALPN: the settings of the connection, what each
//! stream asks for, and the head of HTTP/1.1 that carries the stream to the
//! router of the daemon. Each road keeps its own code, its token, its checks
//! and its brake: an extended CONNECT with `:protocol websocket` is the
//! upgrade of its path; a document, the mint and the reverse road's calls
//! are one request each, answered whole; the HTTP road's one-POST form runs
//! on its stream; each other request of the HTTP road and each probe is
//! asked for again over HTTP/1.1 (`HTTP_1_1_REQUIRED`, RFC 9113 section 7),
//! as they keep a connection as HTTP/1.1 gives it.

use crate::ssh::routes;

/// The ALPN of HTTP/2, which the listener offers before `http/1.1`.
pub const ALPN: &[u8] = b"h2";

/// The streams of one connection at once: the most sessions of a client on
/// one connection.
pub const STREAMS: u32 = 16;

/// The window of each stream; the connection's window is each stream's,
/// together, so that a stream that a slow target holds full takes no other
/// stream's window.
pub const STREAM_WINDOW: u32 = 1 << 20;
pub const CONNECTION_WINDOW: u32 = STREAM_WINDOW * STREAMS;

/// How long a connection with no stream stays, before its GOAWAY.
pub const IDLE_MS: u64 = 120_000;

/// How long a client has to end its side of a WebSocket's stream after the
/// daemon ended its own (END_STREAM), before the stream is reset.
pub const END_WAIT_MS: u64 = 2_000;

/// How long the router has to answer a stream: its dial of a target comes
/// first.
pub const ANSWER_WAIT_MS: u64 = 30_000;

/// The largest body of a request that is taken whole: the mint's is 4 KiB.
pub const BODY: usize = 64 * 1024;
/// The largest answer that is read whole.
pub const ANSWER: usize = 1 << 20;
/// The longest head of an answer of the router.
pub const HEAD: usize = 16 * 1024;

/// The fields of one hop, which HTTP/2 does not carry (RFC 9113 section
/// 8.2.2).
pub const HOP: &[&str] = &["connection", "keep-alive", "proxy-connection", "transfer-encoding", "upgrade", "te"];

/// The longest `Sec-WebSocket-Key` that gets its accept.
const KEY_MAX: usize = 64;

/// What one stream asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// An extended CONNECT of a WebSocket: the upgrade of its path.
    WebSocket,
    /// An answer of the daemon's own: the status and its words.
    Refused(u16, &'static str),
    /// One request, its body and its answer whole.
    Whole,
    /// The HTTP road's one-POST form, on this one stream.
    OnePost,
    /// A request that is asked for again over HTTP/1.1.
    Http1,
}

/// What a stream of `method` to `path` asks for, with the `:protocol` of an
/// extended CONNECT.
pub fn asked(method: &str, protocol: Option<&str>, path: &str) -> Asked {
    let connect = method.eq_ignore_ascii_case("CONNECT");
    match protocol.map(str::to_ascii_lowercase).as_deref() {
        Some("websocket") if connect => Asked::WebSocket,
        Some(_) => Asked::Refused(501, "this relay's extended CONNECT takes websocket alone"),
        None if connect => Asked::Refused(405, "this relay is no proxy: a CONNECT names websocket in :protocol"),
        None if whole(path) => Asked::Whole,
        None if method == "POST" && one_post(path) => Asked::OnePost,
        None => Asked::Http1,
    }
}

/// Whether a request to `path` that is no CONNECT is answered whole: each
/// but the HTTP road's and the probes', which hold their connection as
/// HTTP/1.1 gives it. A client of HTTP/2 that does not ask again over
/// HTTP/1.1, as Node's `fetch`, gets each document, the mint and the
/// reverse road's calls.
pub fn whole(path: &str) -> bool {
    let path = path.split('?').next().unwrap_or_default();
    !(routes::http_road_serves(path) || routes::probe_serves(path))
}

/// Whether `path` is the HTTP road's one-POST form, also as a link of the
/// resumable layer.
pub fn one_post(path: &str) -> bool {
    path.starts_with(routes::path::HTTP_ONE) || path.starts_with(routes::path::HTTP_ONE_LAYER)
}

/// The client's `fields` as lines of HTTP/1.1 on `head`, but for those of
/// one hop and of `skip`. Names are in lower case, as HTTP/2 sends them.
pub fn fields<'a>(head: &mut String, fields: impl IntoIterator<Item = (&'a str, &'a str)>, skip: &[&str]) {
    for (name, value) in fields {
        if HOP.contains(&name) || skip.contains(&name) || has_break(name) || has_break(value) {
            continue;
        }
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
}

/// Whether `text` holds a byte that ends a line of a head.
fn has_break(text: &str) -> bool {
    text.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0))
}

/// The upgrade of HTTP/1.1 that an extended CONNECT to `authority` and
/// `target` (its `:path`) asks for, with `key`, as RFC 8441 sends none
/// (section 5), and the client's fields; else the status and why.
pub fn upgrade_head<'a>(
    authority: Option<&str>,
    target: Option<&str>,
    key: &str,
    sent: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<String, (u16, &'static str)> {
    let authority = authority.filter(|a| !has_break(a)).ok_or((400, "an extended CONNECT names its :authority"))?;
    let target =
        target.filter(|t| !t.is_empty() && !has_break(t)).ok_or((400, "an extended CONNECT names its :path"))?;
    let mut head = format!(
        "GET {target} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\n"
    );
    fields(&mut head, sent, &["host", "sec-websocket-key", "content-length"]);
    head.push_str("\r\n");
    Ok(head)
}

/// The head of a request answered whole: `method` to `target` at
/// `authority`, the client's fields, and the length of its body where it
/// has one or is a POST.
pub fn whole_head<'a>(
    method: &str,
    authority: &str,
    target: &str,
    sent: impl IntoIterator<Item = (&'a str, &'a str)>,
    body: usize,
) -> String {
    let target = if target.is_empty() { "/" } else { target };
    let mut head = format!("{method} {target} HTTP/1.1\r\nHost: {authority}\r\n");
    fields(&mut head, sent, &["host", "content-length"]);
    if body > 0 || method == "POST" {
        head.push_str(&format!("Content-Length: {body}\r\n"));
    }
    head.push_str("\r\n");
    head
}

/// The head of the one-POST form to `target` at `authority`: its body in
/// chunks, as the stream's DATA comes.
pub fn one_post_head<'a>(authority: &str, target: &str, sent: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut head = format!("POST {target} HTTP/1.1\r\nHost: {authority}\r\nTransfer-Encoding: chunked\r\n");
    fields(&mut head, sent, &["host", "content-length"]);
    head.push_str("\r\n");
    head
}

/// The client's `Sec-WebSocket-Key`, trimmed, where it sent one that gets
/// its accept. RFC 8441 (section 5) does without the key and its accept,
/// but undici before 8.12.0, the WebSocket of Node 26.7, checks the accept
/// over HTTP/2 too. Such a client's refused CONNECT is a reset before any
/// header (`CANCEL`): undici drops a status other than 200 there and
/// settles nothing after it.
pub fn client_key(sent: Option<&str>) -> Option<&str> {
    sent.map(str::trim).filter(|k| !k.is_empty() && k.len() <= KEY_MAX)
}

/// The size of a chunk from its line (`1a;ext\r\n`); none for a line that
/// is no size.
pub fn chunk_size(line: &str) -> Option<usize> {
    let hex = line.trim().split(';').next().unwrap_or_default().trim();
    usize::from_str_radix(hex, 16).ok()
}

/// The end of the head in `buf`, after its blank line.
pub fn head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|at| at + 4)
}

#[cfg(test)]
#[path = "http2_tests.rs"]
mod tests;
