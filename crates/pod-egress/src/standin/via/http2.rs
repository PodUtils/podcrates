//! The face of HTTP/2's CONNECT (RFC 9113, section 8.5) with h2's own
//! server, which this crate did not write.

use std::sync::Arc;

use bytes::Bytes;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::{Connect, Mode, Plan, Refusal, Seen, decide, locked, tunnel};

/// The room of the pipe between a stream of HTTP/2 and the TLS sessions of
/// a MITM.
const PIPE: usize = 64 * 1024;

pub(super) async fn serve<S>(tls: S, plan: Arc<Plan>, seen: Arc<Seen>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Ok(mut connection) = h2::server::handshake(tls).await else { return };
    while let Some(Ok((request, mut respond))) = connection.accept().await {
        let (seen, plan) = (seen.clone(), plan.clone());
        tokio::spawn(async move {
            let target = request.uri().authority().map(|a| a.to_string()).unwrap_or_default();
            let authorization =
                request.headers().get("proxy-authorization").and_then(|v| v.to_str().ok()).map(String::from);
            // RFC 9113, section 8.5: a CONNECT has an authority alone.
            let mut connect = Connect::new("HTTP/2", target.clone(), authorization);
            let formed = request.method() == http::Method::CONNECT
                && request.uri().scheme().is_none()
                && request.uri().path_and_query().is_none();
            if !formed || plan.mode == Mode::ResetHttp2 {
                connect.refused = Some(Refusal::Reset);
                locked(&seen.connects).push(connect);
                let reason = if formed { h2::Reason::REFUSED_STREAM } else { h2::Reason::PROTOCOL_ERROR };
                respond.send_reset(reason);
                return;
            }
            let refused = match decide(connect, &plan, &seen).await {
                Ok(origin) => {
                    let answer = http::Response::builder().status(200).body(()).expect("a response of 200");
                    let Ok(send) = respond.send_response(answer, false) else { return };
                    if plan.mitm.is_none() {
                        return bridge(request.into_body(), send, origin).await;
                    }
                    // The TLS of the client is in the stream: a pipe gives
                    // it to the MITM as a byte stream.
                    let (near, far) = tokio::io::duplex(PIPE);
                    let carried = bridge(request.into_body(), send, far);
                    tokio::join!(carried, tunnel(near, origin, &target, &plan, &seen));
                    return;
                }
                Err(refused) => refused,
            };
            let mut answer = http::Response::builder().status(refused.status());
            if refused == Refusal::Credentials {
                answer = answer.header("proxy-authenticate", "Basic realm=\"stand-in\"");
            }
            if let Ok(answer) = answer.body(()) {
                let _ = respond.send_response(answer, true);
            }
        });
    }
}

/// A stream of HTTP/2 and a byte stream (the target's TCP, or a pipe),
/// both ways.
pub(super) async fn bridge<T>(mut recv: h2::RecvStream, mut send: h2::SendStream<Bytes>, other: T)
where
    T: AsyncRead + AsyncWrite,
{
    let (mut rd, mut wr) = tokio::io::split(other);
    let up = async move {
        while let Some(Ok(chunk)) = recv.data().await {
            let _ = recv.flow_control().release_capacity(chunk.len());
            if wr.write_all(&chunk).await.is_err() {
                return;
            }
        }
        let _ = wr.shutdown().await;
    };
    let down = async move {
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let n = match rd.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let mut rest = &buf[..n];
            while !rest.is_empty() {
                send.reserve_capacity(rest.len());
                match std::future::poll_fn(|cx| send.poll_capacity(cx)).await {
                    Some(Ok(0)) => continue,
                    Some(Ok(room)) => {
                        let take = room.min(rest.len());
                        if send.send_data(Bytes::copy_from_slice(&rest[..take]), false).is_err() {
                            return;
                        }
                        rest = &rest[take..];
                    }
                    _ => return,
                }
            }
        }
        let _ = send.send_data(Bytes::new(), true);
    };
    tokio::join!(up, down);
}
