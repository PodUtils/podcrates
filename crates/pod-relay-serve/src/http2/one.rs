//! The one-POST form of the HTTP road over HTTP/2: one stream, a POST to
//! `/v1/http/one/HOST/PORT` whose DATA is the way up and whose answer's
//! DATA is the way down. The stream goes to the router as the same request
//! of HTTP/1.1 on a pipe in memory, its body in chunks; once the road's
//! `200` came, with its mark, the stream's DATA goes up as chunks and the
//! answer's chunks come down as DATA, each as it comes. A refusal of the
//! road goes back whole, with its status and fields.

use std::sync::Arc;

use bytes::Bytes;
use h2::RecvStream;
use h2::server::SendResponse;
use pod_relay_core::http2 as core;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use super::stream::{answer, named, read_head, refuse, route, sent};
use crate::Daemon;
use crate::conn::At;

/// The largest chunk of the answer passed down in one DATA frame.
const DOWN: usize = 64 * 1024;
/// The longest line of a chunk's size, with its extensions.
const LINE_MAX: u64 = 1024;

/// The one-POST form on the stream of `request`.
pub(super) async fn serve(
    request: http::Request<RecvStream>,
    mut respond: SendResponse<Bytes>,
    daemon: Arc<Daemon>,
    at: At,
) {
    let (parts, mut body) = request.into_parts();
    let (Some(authority), target) = named(&parts) else {
        return refuse(&mut respond, 400, "a request names its :authority");
    };
    let head = core::one_post_head(&authority, &target.unwrap_or_default(), sent(&parts.headers));
    let Some(mut pipe) = route(head.into_bytes(), daemon, at).await else {
        return refuse(&mut respond, 502, "relay: the request reached no route");
    };
    let Some((status, buf, end)) = read_head(&mut pipe).await else {
        return refuse(&mut respond, 502, "relay: no answer to the request");
    };
    if status != 200 {
        return answer(&mut pipe, buf, respond).await;
    }
    // The trailer that the road names, which a planned stop sends.
    let named_trailer = pod_core::http1::parse_head(&String::from_utf8_lossy(&buf[..end]))
        .ok()
        .and_then(|(_, _, fields)| fields.into_iter().find(|(name, _)| name == "trailer").map(|(_, value)| value));
    let mut opened = http::Response::builder()
        .status(200)
        .header(http::header::CONTENT_TYPE, "application/octet-stream")
        .header(http::header::CACHE_CONTROL, "no-store");
    if let Some(trailer) = named_trailer {
        opened = opened.header(http::header::TRAILER, trailer);
    }
    let Ok(opened) = opened.body(()) else {
        return;
    };
    let Ok(mut send) = respond.send_response(opened, false) else { return };
    let (from_road, mut to_road) = tokio::io::split(pipe);
    // The bytes up: each DATA frame as one chunk, and the stream's end as
    // the body's last chunk.
    let up = tokio::spawn(async move {
        while let Some(data) = body.data().await {
            let Ok(data) = data else { return };
            let _ = body.flow_control().release_capacity(data.len());
            if data.is_empty() {
                continue;
            }
            let mut chunk = format!("{:x}\r\n", data.len()).into_bytes();
            chunk.extend_from_slice(&data);
            chunk.extend_from_slice(b"\r\n");
            if to_road.write_all(&chunk).await.is_err() || to_road.flush().await.is_err() {
                return;
            }
        }
        let _ = to_road.write_all(b"0\r\n\r\n").await;
        let _ = to_road.flush().await;
    });
    // The bytes down: the answer's chunks, after its head, as DATA.
    let rest = std::io::Cursor::new(buf[end..].to_vec());
    let mut reader = BufReader::new(rest.chain(from_road));
    let ended = down(&mut reader, &mut send).await;
    up.abort();
    match ended {
        // The target's end: the stream's END_STREAM.
        Ok(trailers) if trailers.is_empty() => {
            let _ = send.send_data(Bytes::new(), true);
        }
        // The end that the road named in its trailer (`X-Close` of a
        // planned stop): the stream's trailers.
        Ok(trailers) => {
            let _ = send.send_trailers(trailers);
        }
        // A cut of the road (a limit met, or a planned stop): a reset, as
        // HTTP/1.1 ends with no last chunk.
        Err(()) => send.send_reset(h2::Reason::CANCEL),
    }
}

/// The answer's chunks to `send` as DATA, waiting for the client's window;
/// `Ok` with the trailers at the last chunk, `Err` at a cut or a framing
/// that breaks.
async fn down<R>(reader: &mut BufReader<R>, send: &mut h2::SendStream<Bytes>) -> Result<http::HeaderMap, ()>
where
    R: tokio::io::AsyncRead + Unpin,
{
    loop {
        let mut line = Vec::new();
        let n = (&mut *reader).take(LINE_MAX).read_until(b'\n', &mut line).await.map_err(|_| ())?;
        if n == 0 || !line.ends_with(b"\n") {
            return Err(());
        }
        let mut left = core::chunk_size(&String::from_utf8_lossy(&line)).ok_or(())?;
        if left == 0 {
            return trailers(reader).await;
        }
        while left > 0 {
            let mut data = vec![0u8; left.min(DOWN)];
            reader.read_exact(&mut data).await.map_err(|_| ())?;
            left -= data.len();
            give(send, Bytes::from(data)).await?;
        }
        let mut crlf = [0u8; 2];
        reader.read_exact(&mut crlf).await.map_err(|_| ())?;
        if &crlf != b"\r\n" {
            return Err(());
        }
    }
}

/// The trailer fields after the last chunk, up to the blank line; a field
/// of one hop, or one that HTTP/2 cannot carry, is left out.
async fn trailers<R>(reader: &mut BufReader<R>) -> Result<http::HeaderMap, ()>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut fields = http::HeaderMap::new();
    loop {
        let mut line = Vec::new();
        let n = (&mut *reader).take(LINE_MAX).read_until(b'\n', &mut line).await.map_err(|_| ())?;
        if n == 0 || !line.ends_with(b"\n") {
            return Err(());
        }
        let text = String::from_utf8_lossy(&line);
        let Some((name, value)) = text.trim_end().split_once(':') else { return Ok(fields) };
        let name = name.trim().to_ascii_lowercase();
        if core::HOP.contains(&name.as_str()) {
            continue;
        }
        if let (Ok(name), Ok(value)) = (http::HeaderName::try_from(name), http::HeaderValue::from_str(value.trim())) {
            fields.append(name, value);
        }
    }
}

/// `data` as DATA, once the client's window has room for each part of it.
async fn give(send: &mut h2::SendStream<Bytes>, mut data: Bytes) -> Result<(), ()> {
    while !data.is_empty() {
        send.reserve_capacity(data.len());
        let room = std::future::poll_fn(|cx| send.poll_capacity(cx)).await.ok_or(())?.map_err(|_| ())?;
        let part = data.split_to(room.min(data.len()));
        send.send_data(part, false).map_err(|_| ())?;
    }
    Ok(())
}
