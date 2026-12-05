//! The edge of Cloudflare and the origin of `cloudflared` for a TCP
//! application behind Cloudflare Access, on the loopback, over plain TCP:
//! the client of [`crate::cloudflare`] with the feature `plain-ws` reaches
//! it. Access checks the service token of each upgrade, and answers 403,
//! or a redirect to its login page, when the token is not the one of its
//! policy. An upgrade that it admits goes to a target on the loopback, and
//! each message of the client to the target, as the origin carries it.

use std::io;
use std::sync::{Arc, Mutex};

use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};

use super::{Task, locked};
use crate::cloudflare::{CLIENT_ID, CLIENT_SECRET, LOGIN_PATH};

/// The policy of the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Policy {
    /// No Access in front: each upgrade goes on.
    Open,
    /// The one service token that the policy allows; any other gets 403.
    ServiceToken { client_id: String, client_secret: String },
    /// As `ServiceToken`, but any other gets a redirect to the login page,
    /// as an organization of before 2026-10-05 answers.
    LoginPage { client_id: String, client_secret: String },
}

/// One upgrade as the edge read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// The target of the request line.
    pub path: String,
    /// Its `Host`.
    pub host: String,
    /// Whether its service token is the one of the policy.
    pub admitted: bool,
}

/// What the edge saw: each upgrade.
#[derive(Debug, Default)]
pub struct Seen {
    pub requests: Vec<Asked>,
}

/// An edge that runs: its port, and what it saw.
pub type Stand = super::Stand<Mutex<Seen>>;

/// An edge on a free port of the loopback with `policy`, whose origin is
/// `target` on the loopback.
pub async fn start(policy: Policy, target: u16) -> io::Result<Stand> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let kept = seen.clone();
    let task = tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(serve(tcp, policy.clone(), target, kept.clone()));
        }
    });
    Ok(Stand { port, seen, task: Task::of(task) })
}

/// Whether `head` holds the service token of `policy`.
fn admits(head: &pod_proxy::http::Request, policy: &Policy) -> bool {
    match policy {
        Policy::Open => true,
        Policy::ServiceToken { client_id, client_secret } | Policy::LoginPage { client_id, client_secret } => {
            head.header(CLIENT_ID) == Some(client_id.as_str())
                && head.header(CLIENT_SECRET) == Some(client_secret.as_str())
        }
    }
}

fn refusal(policy: &Policy, host: &str) -> String {
    match policy {
        Policy::LoginPage { .. } => format!(
            "HTTP/1.1 302 Found\r\nLocation: https://team.cloudflareaccess.com{LOGIN_PATH}/{host}?kid=k1\r\n\
             Content-Length: 0\r\n\r\n"
        ),
        _ => "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\n\r\nForbidden".to_string(),
    }
}

async fn serve(mut tcp: TcpStream, policy: Policy, target: u16, seen: Arc<Mutex<Seen>>) {
    let Ok((head, pending)) = pod_proxy::http::read_request(&mut tcp, Vec::new()).await else { return };
    let host = head.header("host").unwrap_or_default().to_string();
    let admitted = admits(&head, &policy);
    locked(&seen).requests.push(Asked { path: head.target.clone(), host: host.clone(), admitted });
    if !admitted {
        let _ = tcp.write_all(refusal(&policy, &host).as_bytes()).await;
        return;
    }
    let (Ok(key), Ok(origin)) = (pod_ws::server::check_upgrade(&head), TcpStream::connect(("127.0.0.1", target)).await)
    else {
        let _ = tcp.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
        return;
    };
    if tcp.write_all(&pod_ws::server::switching(&key)).await.is_ok() {
        // gorilla/websocket applies the mask of each frame of a client.
        super::wstunnel::pump(tcp, pending, origin, true, false, |_| {}).await;
    }
}
