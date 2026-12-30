//! The answers of the HTTP road's sessions (`pod_relay::http_road`, the
//! wire): a batch up, stored once by its number; the bytes down from an
//! offset, in an answer that streams them and ends a moment after nothing
//! more came; both in one whole answer for the serial form; the end. Each
//! answer says the batches that the target took (`X-Ack`), and a refusal's
//! words start with the road's word, as each error of the relay starts with
//! its path's.
//!
//! The answers keep the invariants 6 to 10 of the wire, which `pod-relay`'s
//! client holds the road to: the answer that stores a batch, first or again,
//! names it (`X-Seq`); a refusal of the road names its reason (`X-Refuse`:
//! `full`, `unknown session`, `not allowed`); the last batch carries the
//! bytes up (`total=`); a clean end carries the bytes down (`X-Total`).

use std::sync::Arc;
use std::time::Duration;

use pod_core::text::one_line;
use pod_proxy::http::request::Request;
use pod_relay::http_road::window::Refusal;
use pod_relay::http_road::{ACK, CLOSE, DOWN_MAX, OFFSET, Query, REFUSE, SEQ, TOTAL, WAIT_MAX, close_value};
use pod_relay_core::ssh::http_road::{Ready, chunk, total_of};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::sessions::{Session, Stored};

/// How long a body's next bytes may take.
const BODY_WAIT: Duration = Duration::from_secs(30);
/// The bytes of one chunk of an answer down.
const CHUNK: usize = 32 * 1024;
/// How long an answer down waits for more bytes, once it sent each that
/// was there, before it ends.
const LINGER: Duration = Duration::from_millis(20);

/// The reason phrase of each status that the road answers with.
fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        _ => pod_core::http1::reason(status),
    }
}

/// A whole answer of `status`, with `headers` and `body` of the type
/// `kind`; with `keep`, its connection goes on after it.
pub fn whole(status: u16, headers: &[(&str, String)], body: &[u8], kind: &str, keep: bool) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} {}\r\nCache-Control: no-store\r\n", reason(status));
    for (name, value) in headers {
        out.push_str(&format!("{name}: {}\r\n", one_line(value)));
    }
    // A 204 has no body, and says no length (RFC 9110, section 8.6).
    if status != 204 {
        if !body.is_empty() {
            out.push_str(&format!("Content-Type: {kind}\r\n"));
        }
        out.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if !keep {
        out.push_str("Connection: close\r\n");
    }
    out.push_str("\r\n");
    let mut out = out.into_bytes();
    out.extend_from_slice(body);
    out
}

/// A refusal of `status` with `words`, as text.
pub fn refuse(status: u16, words: &str, headers: &[(&str, String)], keep: bool) -> Vec<u8> {
    let body = format!("{}\n", one_line(words));
    whole(status, headers, body.as_bytes(), "text/plain; charset=utf-8", keep)
}

/// A refusal of the road, `reason`'s status with its word in `X-Refuse`, so
/// that the client tells it from a hop's trouble: `full` asks for the same
/// request later, the others stop the session.
pub fn refusal(reason: Refusal, words: &str, headers: &[(&str, String)], keep: bool) -> Vec<u8> {
    refusal_with_status(reason.status(), reason, words, headers, keep)
}

/// A bad target takes 400 and still carries the policy refusal.
pub(super) fn refusal_with_status(
    status: u16,
    reason: Refusal,
    words: &str,
    headers: &[(&str, String)],
    keep: bool,
) -> Vec<u8> {
    let mut all = headers.to_vec();
    all.push((REFUSE, reason.word().to_string()));
    all.push((pod_ws::client::ANSWER_HEADER, pod_ws::client::ANSWER.to_string()));
    refuse(status, words, &all, keep)
}

/// `410` for a session that ended, with its code and reason in `X-Close`;
/// a clean end with the bytes down of the whole session in `X-Total`, which
/// the client fails when they are not the bytes that came.
fn gone(session: &Session, at: Option<u64>, keep: bool) -> Vec<u8> {
    session.with(|st| st.flow.tell());
    let (code, why) = session.ended().unwrap_or((1000, String::new()));
    let mut headers = vec![(CLOSE, close_value(code, &why)), (ACK, session.acked().to_string())];
    headers.extend(at.map(|at| (OFFSET, at.to_string())));
    if code == 1000 {
        headers.push((TOTAL, session.down_total().to_string()));
    }
    refuse(410, &format!("http: the session ended: {code} {why}"), &headers, keep)
}

/// `204`: nothing down yet, with `more` headers.
fn nothing(session: &Session, at: u64, more: &[(&str, String)], keep: bool) -> Vec<u8> {
    let mut headers = vec![(OFFSET, at.to_string()), (ACK, session.acked().to_string())];
    headers.extend_from_slice(more);
    whole(204, &headers, &[], "", keep)
}

/// Write `reply`: `Some(keep)` once it went, `None` when the client is gone.
pub async fn write<S: AsyncWrite + Unpin>(stream: &mut S, reply: Vec<u8>, keep: bool) -> Option<bool> {
    if stream.write_all(&reply).await.is_err() || stream.flush().await.is_err() {
        return None;
    }
    Some(keep)
}

/// The body of `head`, `max` bytes at most, its first bytes in `pending`:
/// the body, and the bytes after it, which are the next request's. `Err`
/// holds the refusal, or `None` for a client that went away.
pub async fn body<S: AsyncRead + Unpin>(
    stream: &mut S,
    head: &Request,
    mut pending: Vec<u8>,
    max: usize,
) -> Result<(Vec<u8>, Vec<u8>), Option<(u16, String)>> {
    if head.has("transfer-encoding") {
        return Err(Some((411, "http: a batch goes with its Content-Length".into())));
    }
    let length = match head.header("content-length") {
        None => 0,
        Some(value) => match value.parse::<usize>() {
            Ok(length) => length,
            Err(_) => return Err(Some((400, "http: a length that is no number".into()))),
        },
    };
    if length > max {
        return Err(Some((413, format!("http: a body of {max} bytes at most"))));
    }
    let mut chunk = vec![0u8; 16 * 1024];
    while pending.len() < length {
        match tokio::time::timeout(BODY_WAIT, stream.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => pending.extend_from_slice(&chunk[..n]),
            _ => return Err(None),
        }
    }
    let rest = pending.split_off(length);
    Ok((pending, rest))
}

/// The batch `seq` into the window: the number that the answer names in
/// `X-Seq`, or the answer to a batch that was not stored.
async fn stored(session: &Session, seq: u64, batch: Vec<u8>, q: &Query, keep: bool) -> Result<u64, Vec<u8>> {
    let total = total_of(q.fin, q.total).map_err(|why| refuse(400, why, &[], keep))?;
    let acked = || (ACK, session.acked().to_string());
    match session.store(seq, batch, total).await {
        Stored::Acked(n) => Ok(n),
        Stored::Full => {
            let why = "http: the target has not taken the batches before it";
            Err(refusal(Refusal::Full, why, &[acked(), ("Retry-After", "1".to_string())], keep))
        }
        Stored::Conflict(next) => {
            let why = format!("http: the batch {seq} came, where the next is {next}");
            Err(refuse(409, &why, &[acked()], keep))
        }
        Stored::Ended => Err(gone(session, None, keep)),
    }
}

/// `POST .../up?seq=N[&fin=1&total=BYTES]`: one batch, stored once, and
/// acknowledged by its number each time it comes.
pub async fn up<S>(stream: &mut S, session: &Arc<Session>, q: Query, batch: Vec<u8>, keep: bool) -> Option<bool>
where
    S: AsyncWrite + Unpin,
{
    let Some(seq) = q.seq else {
        return write(stream, refuse(400, "http: a batch takes seq=N", &[], keep), keep).await;
    };
    let reply = match stored(session, seq, batch, &q, keep).await {
        Ok(n) => whole(204, &[(SEQ, n.to_string()), (ACK, session.acked().to_string())], &[], "", keep),
        Err(reply) => reply,
    };
    write(stream, reply, keep).await
}

/// `GET .../down?at=OFFSET&wait=MS`: the target's bytes from OFFSET, which
/// says that each byte before it came. With bytes there, a `200` that
/// streams them, in chunks on a kept connection and to its end on another,
/// until nothing more came for a moment or `DOWN_MAX` went; else, after the
/// wait, a whole `204`.
pub async fn down<S>(stream: &mut S, session: &Arc<Session>, q: Query, keep: bool) -> Option<bool>
where
    S: AsyncWrite + Unpin,
{
    let generation = session.newest();
    let Some(at) = q.at else {
        return write(stream, refuse(400, "http: the bytes down take at=OFFSET", &[], keep), keep).await;
    };
    if let Err(why) = session.ack(at) {
        return write(stream, refuse(409, &why, &[], keep), keep).await;
    }
    let wait = Duration::from_millis(q.wait_ms.unwrap_or(0)).min(WAIT_MAX);
    match session.ready(at, wait, Some(generation)).await {
        Ready::Bytes => {}
        Ready::Nothing => return write(stream, nothing(session, at, &[], keep), keep).await,
        Ready::Done => {
            session.end(1000, "target closed");
            return write(stream, gone(session, Some(at), keep), keep).await;
        }
        Ready::Ended => return write(stream, gone(session, Some(at), keep), keep).await,
    }
    let framing = if keep { "Transfer-Encoding: chunked\r\n" } else { "Connection: close\r\n" };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\n{OFFSET}: {at}\r\n\
         {framing}\r\n"
    );
    if stream.write_all(head.as_bytes()).await.is_err() {
        return None;
    }
    let (mut pos, mut sent) = (at, 0usize);
    while sent < DOWN_MAX {
        let bytes = session.take_from(pos, CHUNK.min(DOWN_MAX - sent));
        if bytes.is_empty() {
            // A moment for more, then the end: a hop that holds an answer to
            // its end holds a short one.
            match session.ready(pos, LINGER, Some(generation)).await {
                Ready::Bytes => continue,
                _ => break,
            }
        }
        let framed = if keep { chunk(&bytes) } else { bytes.clone() };
        if stream.write_all(&framed).await.is_err() || stream.flush().await.is_err() {
            return None;
        }
        session.progress();
        pos += bytes.len() as u64;
        sent += bytes.len();
    }
    if keep && (stream.write_all(b"0\r\n\r\n").await.is_err() || stream.flush().await.is_err()) {
        return None;
    }
    Some(keep)
}

/// `POST .../x?[seq=N&]at=OFFSET&wait=MS[&fin=1&total=BYTES]`, the serial
/// form: the batch, when one came, then the bytes down from OFFSET in a
/// whole answer, which names the batch in `X-Seq`. An exchange that carried
/// a batch does not wait for bytes down, so that the next batch goes at
/// once.
pub async fn exchange<S>(stream: &mut S, session: &Arc<Session>, q: Query, batch: Vec<u8>, keep: bool) -> Option<bool>
where
    S: AsyncWrite + Unpin,
{
    // The batch's number, for each answer with bytes down or none.
    let mut seq_header = Vec::new();
    match q.seq {
        Some(seq) => match stored(session, seq, batch, &q, keep).await {
            Ok(n) => seq_header.push((SEQ, n.to_string())),
            Err(reply) => return write(stream, reply, keep).await,
        },
        None if !batch.is_empty() => {
            return write(stream, refuse(400, "http: a batch takes seq=N", &[], keep), keep).await;
        }
        None => {}
    }
    let Some(at) = q.at else {
        return write(stream, refuse(400, "http: an exchange takes at=OFFSET", &[], keep), keep).await;
    };
    if let Err(why) = session.ack(at) {
        return write(stream, refuse(409, &why, &[], keep), keep).await;
    }
    let asked = Duration::from_millis(q.wait_ms.unwrap_or(0)).min(WAIT_MAX);
    let wait = if q.seq.is_some() { Duration::ZERO } else { asked };
    let reply = match session.ready(at, wait, None).await {
        Ready::Bytes => {
            let bytes = session.take_from(at, DOWN_MAX);
            session.progress();
            let mut headers = vec![(OFFSET, at.to_string()), (ACK, session.acked().to_string())];
            headers.extend_from_slice(&seq_header);
            whole(200, &headers, &bytes, "application/octet-stream", keep)
        }
        Ready::Nothing => nothing(session, at, &seq_header, keep),
        Ready::Done => {
            session.end(1000, "target closed");
            gone(session, Some(at), keep)
        }
        Ready::Ended => gone(session, Some(at), keep),
    };
    write(stream, reply, keep).await
}

/// `POST .../close`: the session ends at once.
pub async fn close<S: AsyncWrite + Unpin>(stream: &mut S, session: &Arc<Session>, keep: bool) -> Option<bool> {
    session.end(1000, "client closed");
    write(stream, whole(204, &[], &[], "", keep), keep).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_204_says_no_length_and_a_refusal_its_words_and_its_end() {
        let none = String::from_utf8(whole(204, &[(ACK, "3".to_string())], &[], "", true)).unwrap();
        assert_eq!(none, "HTTP/1.1 204 No Content\r\nCache-Control: no-store\r\nX-Ack: 3\r\n\r\n");
        let refused = String::from_utf8(refuse(404, "http: no such session", &[], false)).unwrap();
        assert!(refused.starts_with("HTTP/1.1 404 Not Found\r\n"), "{refused}");
        assert!(
            refused.contains("Content-Length: 22\r\nConnection: close\r\n\r\nhttp: no such session\n"),
            "{refused}"
        );
        assert_eq!(chunk(b"hello"), b"5\r\nhello\r\n");
    }
}
