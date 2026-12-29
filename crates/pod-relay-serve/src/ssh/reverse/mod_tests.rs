//! The reverse road's own tests: its paths, its tokens, its frames and a planned stop.

use pod_proxy::http::request;
use pod_relay::reverse::control::{self, NodeInbound, NodeLimits};
use pod_relay_core::ssh::routes::reverse_serves as serves;

use super::*;

fn head(target: &str, token: Option<&str>) -> Request {
    let header = token.map(|t| format!("X-Relay-Token: {t}\r\n")).unwrap_or_default();
    let text = format!("GET {target} HTTP/1.1\r\nHost: relay-a.test\r\n{header}\r\n");
    request::parse_request(text.as_bytes()).unwrap()
}

/// The upgrade of a socket at `path` with `token`.
fn upgrade(path: &str, token: &str) -> Request {
    let text = format!(
        "GET {path} HTTP/1.1\r\nHost: relay-a.test\r\nX-Relay-Token: {token}\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    request::parse_request(text.as_bytes()).unwrap()
}

/// The answer of an upgrade that `near` reads, up to its empty line.
async fn answer_of(near: &mut tokio::io::DuplexStream) -> String {
    use tokio::io::AsyncReadExt;
    let mut answer = Vec::new();
    while !answer.ends_with(b"\r\n\r\n") {
        let byte = tokio::time::timeout(Duration::from_secs(10), near.read_u8()).await;
        answer.push(byte.expect("an answer in time").expect("an answer"));
    }
    String::from_utf8(answer).expect("text")
}

fn token_of_head(head: &Request) -> Option<String> {
    token_of(head.header(TOKEN_HEADER), &head.target)
}

#[test]
fn the_paths_of_the_reverse_road_are_its_own() {
    for path in ["/v1/pair", "/v1/node/p-a", "/v1/connect/p-a", "/v1/status/p-a", "/v1/stop/p-a"] {
        assert!(serves(path), "{path}");
    }
    assert!(serves("/v1/renew/p-a"), "the role's renewal");
    assert!(serves("/v1/rotate/p-a"), "the role's rotation of a stop token");
    assert!(serves("/v1/halt/p-a") && serves("/v1/resume/p-a"), "the owner's halt");
    for path in ["/v1/mint", "/v1/pairs", "/connect/h/22", "/health", "/v1/nodes/p-a"] {
        assert!(!serves(path), "{path}");
    }
}

#[test]
fn a_token_comes_from_its_header_first_then_from_the_query() {
    assert_eq!(token_of_head(&head("/v1/status/p-a", Some("aaaa"))).as_deref(), Some("aaaa"));
    assert_eq!(token_of_head(&head("/v1/status/p-a?x=1&token=bbbb", None)).as_deref(), Some("bbbb"));
    assert_eq!(token_of_head(&head("/v1/status/p-a?token=bbbb", Some("aaaa"))).as_deref(), Some("aaaa"));
    assert_eq!(token_of_head(&head("/v1/status/p-a", None)), None);
}

#[test]
fn podssh_s_node_reads_each_frame_that_the_role_sends_it() {
    let mut limits = NodeLimits::conservative();
    match control::parse_inbound(hello(true, true, Said::default()).as_bytes()).unwrap() {
        NodeInbound::Hello(hello) => {
            limits.apply(&hello);
            assert!(pod_e2e::legs::offered(&hello.extra), "the tokens of one leg");
            assert!(pod_relay::reverse::legs::says_rotation(&hello), "the stop token's rotation");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(limits, NodeLimits { max_sessions: 64, max_frame_bytes: 65536 });
    match control::parse_inbound(hello(false, true, Said::default()).as_bytes()).unwrap() {
        NodeInbound::Hello(hello) => assert!(!pod_e2e::legs::offered(&hello.extra), "a carrier's offers none"),
        other => panic!("{other:?}"),
    }
    let digest = [7u8; 32];
    let told = control::parse_inbound(spent(&digest).as_bytes()).unwrap();
    assert!(matches!(&told, NodeInbound::Spent { digest: d } if *d == pairs::hex(&digest)), "{told:?}");
    let mut link = link::Link::default();
    link.claim(1, false);
    let id = link.new_id().unwrap();
    assert!(
        matches!(control::parse_inbound(open(&id).as_bytes()).unwrap(), NodeInbound::Open { id: i } if i == id.as_str())
    );
    let closed = control::parse_inbound(close(&id, Some("relay backpressure")).as_bytes()).unwrap();
    assert!(matches!(closed, NodeInbound::Close { reason: Some(r), .. } if r == "relay backpressure"));
    assert!(matches!(
        control::parse_inbound(close(&id, None).as_bytes()).unwrap(),
        NodeInbound::Close { reason: None, .. }
    ));
    assert_ne!(link.new_id().unwrap(), id, "each id is drawn");
}

/// A road that mints for anyone, with no listener: its requests come on
/// pipes.
fn config() -> Arc<Ssh> {
    Arc::new(Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).expect("random bytes"))
}

/// PodUtils/podssh@T-255: while a planned stop closes each socket, a node or an operator
/// that would join gets `503` and a second to wait, not a socket that the
/// stop cuts with no Close; once it is over, the role takes them again.
#[tokio::test]
async fn while_a_planned_stop_runs_no_socket_joins() {
    use tokio::io::AsyncReadExt;
    let ssh = config();
    let made = ssh.pairs.make(now_ms()).unwrap();
    let held = ssh.pairs.hold_joins();
    let sockets =
        [(format!("/v1/node/{}", made.name), &made.node), (format!("/v1/connect/{}", made.name), &made.connect)];
    for (path, token) in sockets {
        let head = upgrade(&path, token);
        let (mut near, far) = tokio::io::duplex(4096);
        // Each wait is bounded: a socket that joined would be served on.
        let asked = request(far, head, Vec::new(), ssh.clone(), None, None);
        let _ = tokio::time::timeout(Duration::from_secs(5), asked).await;
        let mut answer = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), near.read_to_end(&mut answer)).await;
        let answer = String::from_utf8_lossy(&answer);
        assert!(answer.starts_with("HTTP/1.1 503 "), "{path}: {answer}");
        assert!(answer.contains("Retry-After: 1\r\n"), "{path}: {answer}");
        assert!(answer.ends_with("reverse: relay restarting\n"), "{path}: {answer}");
    }
    drop(held);
    assert!(!ssh.pairs.stopping(), "the role takes sockets again once the stop is over");
}

/// PodUtils/podssh@T-1125: the owner's line of a reverse refusal names the kind of request
/// and why no pair took it; the client's words stay `reverse: forbidden`.
#[test]
fn a_reverse_refusal_says_its_cause_to_the_owner_alone() {
    let ssh = config();
    let made = ssh.pairs.make(now_ms()).expect("a pair");
    let gone = "p-0000000000000000";
    // (kind, name, token, the cause)
    let rows: [(&str, &str, Option<&str>, &str); 5] = [
        ("node", "bad name!", Some("t"), "a node's socket: its name is no pair's name"),
        ("status", made.name.as_str(), None, "a status: it carried no token"),
        ("rotate", gone, Some("t"), "a rotation: no pair of its name is held"),
        ("connect", made.name.as_str(), Some("zzzz"), "an operator's socket: its token does not open that pair for it"),
        ("nonsense", made.name.as_str(), Some("zzzz"), "a request: its token does not open"),
    ];
    for (kind, name, token, cause) in rows {
        let said = forbidden(&ssh, kind, name, token);
        assert!(said.starts_with(cause), "{kind} {name}: {said}");
        assert!(!said.contains("bad name!") && !said.contains("zzzz"), "no text of the client's: {said}");
        let line = owner_line(&ssh, kind, name, token);
        assert_eq!(line, format!("refused 403 reverse: forbidden ({said})"), "{kind} {name}");
    }
    // A node's socket of a pair's name with no token is a node's probe at
    // its start, said as one; with a bad name, it is a refusal.
    let probe = owner_line(&ssh, "node", &made.name, None);
    assert!(probe.starts_with("probe 403 reverse: forbidden (a node's socket with no token"), "{probe}");
    let bad = owner_line(&ssh, "node", "bad name!", None);
    assert!(bad.starts_with("refused 403 reverse: forbidden (a node's socket: its name"), "{bad}");
}

/// The socket of a node and the one of an operator each read at most
/// [`outbox::READS`]: fragments past it get `1009`, before their message is
/// whole.
#[tokio::test]
async fn each_socket_of_the_road_ends_a_message_without_end() {
    use pod_ws::close::close_code_and_reason;
    use pod_ws::frame;
    use tokio::io::AsyncWriteExt;
    const LIMIT: Duration = Duration::from_secs(10);
    let ssh = config();
    let made = ssh.pairs.make(now_ms()).unwrap();
    let node = (format!("/v1/node/{}", made.name), &made.node);
    let operator = (format!("/v1/connect/{}", made.name), &made.connect);
    // The second node is a good one, for the leg of the operator.
    let mut held = Vec::new();
    for ((path, token), bad) in [(&node, true), (&node, false), (&operator, true)] {
        let head = upgrade(path, token);
        let (mut near, far) = tokio::io::duplex(1 << 20);
        let served = tokio::spawn(request(far, head, Vec::new(), ssh.clone(), None, None));
        let answer = answer_of(&mut near).await;
        assert!(answer.starts_with("HTTP/1.1 101 "), "{path}: {answer}");
        if !bad {
            held.push(near);
            continue;
        }
        for n in 0..5 {
            let opcode = if n == 0 { frame::OPCODE_BINARY } else { frame::OPCODE_CONTINUATION };
            let piece = frame::encode_slice(false, opcode, &[7; 64 * 1024], frame::Role::Client, [1; 4]);
            near.write_all(&piece).await.expect("the socket reads");
        }
        let end = pod_ws::session::RelaySession::new(near, Vec::new(), None, LIMIT);
        let closed = async {
            loop {
                let read = end.read_frame().await.expect("a Close");
                if read.opcode == frame::OPCODE_CLOSE {
                    return close_code_and_reason(&read.payload).0;
                }
            }
        };
        assert_eq!(tokio::time::timeout(LIMIT, closed).await.expect("a Close in time"), Some(1009), "{path}");
        drop(end);
        tokio::time::timeout(LIMIT, served).await.expect("the socket ends").unwrap();
    }
}

/// The stream of a node's upgrade. At its first write, which holds the first byte
/// of the `101`, an operator comes: the role sends the node its `open`.
struct AtTheAnswer {
    stream: tokio::io::DuplexStream,
    pair: Arc<link::Pair>,
    open: Option<String>,
}

impl AsyncRead for AtTheAnswer {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for AtTheAnswer {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if let Some(open) = self.open.take() {
            let node = self.pair.lock().sockets.node_outbox();
            node.expect("the pair has the node's writer before the node reads its 101").text(open);
        }
        std::pin::Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// A node is online at its `101`, so an operator that comes at that moment finds
/// it, and does not hear `1011 node unavailable` (T-4586). Its `open` goes after
/// the `hello`.
#[tokio::test]
async fn an_operator_that_comes_at_the_node_s_101_finds_the_node() {
    const LIMIT: Duration = Duration::from_secs(10);
    let ssh = config();
    let made = ssh.pairs.make(now_ms()).unwrap();
    let pair = ssh.pairs.named(&made.name).expect("the pair");
    let id = SessionId::parse(&[b'1'; 32]).unwrap();
    let (mut near, far) = tokio::io::duplex(1 << 16);
    let far = AtTheAnswer { stream: far, pair, open: Some(open(&id)) };
    let head = upgrade(&format!("/v1/node/{}", made.name), &made.node);
    let served = tokio::spawn(request(far, head, Vec::new(), ssh.clone(), None, None));
    let answer = answer_of(&mut near).await;
    assert!(answer.starts_with("HTTP/1.1 101 "), "{answer}");
    let node = pod_ws::session::RelaySession::new(near, Vec::new(), None, LIMIT);
    let mut heard = Vec::new();
    for _ in 0..2 {
        let read = tokio::time::timeout(LIMIT, node.read_frame()).await.expect("a frame in time").expect("a frame");
        heard.push(control::parse_inbound(&read.payload).expect("a frame that a node reads"));
    }
    assert!(
        matches!(&heard[..], [NodeInbound::Hello(_), NodeInbound::Open { id: opened }] if opened == id.as_str()),
        "{heard:?}"
    );
    drop(node);
    tokio::time::timeout(LIMIT, served).await.expect("the socket ends").unwrap();
}
