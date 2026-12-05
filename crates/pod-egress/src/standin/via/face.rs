//! The faces of HTTP/1.1's CONNECT (on TLS or on plain TCP) and of SOCKS5.

use pod_proxy::Credentials;
use pod_proxy::serve::{CMD_CONNECT, REPLY_COMMAND_NOT_SUPPORTED, REPLY_SUCCEEDED, read_socks5, socks5_reply};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use super::{Connect, Plan, Refusal, SOCKS5, Seen, decide, tunnel};

/// One CONNECT of HTTP/1.1, its head read a byte at a time: no byte of the
/// tunnel is read with it.
pub(super) async fn serve_h1<S: AsyncRead + AsyncWrite + Unpin>(mut client: S, plan: &Plan, seen: &Seen) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match client.read(&mut byte).await {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let target = head.split(' ').nth(1).unwrap_or_default().to_string();
    let authorization = head
        .split("\r\n")
        .filter_map(|l| l.split_once(':'))
        .find(|(n, _)| n.trim().eq_ignore_ascii_case("proxy-authorization"))
        .map(|(_, v)| v.trim().to_string());
    match decide(Connect::new("HTTP/1.1", target.clone(), authorization), plan, seen).await {
        Ok(origin) => {
            if client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_ok() {
                tunnel(client, origin, &target, plan, seen).await;
            }
        }
        Err(Refusal::Credentials) => {
            let answer = "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic \
                          realm=\"stand-in\"\r\nContent-Length: 0\r\n\r\n";
            let _ = client.write_all(answer.as_bytes()).await;
        }
        Err(refused) => {
            let answer = format!("HTTP/1.1 {} No\r\nContent-Length: 0\r\n\r\n", refused.status());
            let _ = client.write_all(answer.as_bytes()).await;
        }
    }
}

/// One SOCKS5 request with the server face of `pod-proxy`: CONNECT alone.
pub(super) async fn serve_socks5(mut client: TcpStream, plan: &Plan, seen: &Seen) {
    let credentials = plan.credentials.as_ref().and_then(|(user, password)| Credentials::new(user, password).ok());
    let Ok((command, target)) = read_socks5(&mut client, credentials.as_ref()).await else { return };
    if command != CMD_CONNECT {
        let _ = socks5_reply(&mut client, REPLY_COMMAND_NOT_SUPPORTED, None).await;
        return;
    }
    let authority = pod_proxy::host::authority(&target.host(), target.port());
    match decide(Connect::new(SOCKS5, authority.clone(), None), plan, seen).await {
        Ok(origin) => {
            let bound = origin.local_addr().ok();
            if socks5_reply(&mut client, REPLY_SUCCEEDED, bound).await.is_ok() {
                tunnel(client, origin, &authority, plan, seen).await;
            }
        }
        Err(refused) => {
            let _ = socks5_reply(&mut client, refused.reply(), None).await;
        }
    }
}
