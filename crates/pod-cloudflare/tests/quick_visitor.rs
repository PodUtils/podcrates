//! The node's visitor and HTTP origin run in the caller's process.
use pod_cloudflare::cloudflare::stream::{ConnectRequest, ConnectionType, read_connect_response};
use pod_cloudflare::metrics::Metrics;
use pod_cloudflare::proxy::{EdgeReader, EdgeWriter};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

fn edge(data: Vec<u8>) -> (EdgeReader, EdgeWriter, tokio::io::DuplexStream) {
    let (writer, peer) = tokio::io::duplex(4096);
    (Box::pin(futures::io::Cursor::new(data)), Box::pin(writer.compat_write()), peer)
}

#[tokio::test]
async fn the_visitor_receives_the_unmasked_payload() {
    let request = ConnectRequest {
        dest: "https://node.test/session".into(),
        conn_type: ConnectionType::Websocket,
        metadata: vec![("HttpHeader:Sec-WebSocket-Key".into(), "dGhlIHNhbXBsZSBub25jZQ==".into())],
    };
    let (reader, writer, peer) =
        edge(vec![0x82, 0x83, 1, 2, 3, 4, b'a' ^ 1, b'b' ^ 2, b'c' ^ 3, 0x88, 0x80, 4, 3, 2, 1]);
    let visit = |mut pipe: tokio::io::DuplexStream| async move {
        let mut data = [0; 3];
        pipe.read_exact(&mut data).await.unwrap();
        assert_eq!(&data, b"abc");
    };
    pod_cloudflare::ws::serve_visitor(&request, reader, writer, visit, &Metrics::new()).await.unwrap();
    let (_, meta) = read_connect_response(&mut peer.compat()).await.unwrap();
    assert!(meta.contains(&("HttpStatus".into(), "101".into())));
}

#[tokio::test]
async fn the_in_process_origin_serves_its_request_and_body() {
    let request = ConnectRequest {
        dest: "https://node.test/role".into(),
        conn_type: ConnectionType::Http,
        metadata: vec![("HttpMethod".into(), "POST".into()), ("HttpHeader:Content-Length".into(), "3".into())],
    };
    let (reader, writer, peer) = edge(b"abc".to_vec());
    let (pipe, app) = tokio::io::duplex(4096);
    let origin = async move {
        let mut app = BufReader::new(app);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            assert_ne!(app.read_line(&mut head).await.unwrap(), 0);
        }
        assert!(head.starts_with("POST /role "));
        let mut data = [0; 3];
        app.read_exact(&mut data).await.unwrap();
        assert_eq!(&data, b"abc");
        app.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await.unwrap();
    };
    let options = Default::default();
    let metrics = Metrics::new();
    let served = pod_cloudflare::proxy::forward_connected(Box::new(pipe), &options, &request, reader, writer, &metrics);
    let (result, ()) = tokio::join!(served, origin);
    result.unwrap();
    let mut peer = peer.compat();
    let (_, meta) = read_connect_response(&mut peer).await.unwrap();
    assert!(meta.contains(&("HttpStatus".into(), "200".into())));
    let mut body = Vec::new();
    futures::AsyncReadExt::read_to_end(&mut peer, &mut body).await.unwrap();
    assert_eq!(body, b"ok");
}

#[tokio::test]
async fn a_failed_upgrade_does_not_start_a_visitor() {
    let request = ConnectRequest {
        dest: "https://node.test/session".into(),
        conn_type: ConnectionType::Websocket,
        metadata: vec![("HttpHeader:Sec-WebSocket-Key".into(), "key".into())],
    };
    let (reader, writer, peer) = edge(vec![]);
    drop(peer);
    let called = std::cell::Cell::new(false);
    let visit = |_| {
        called.set(true);
        std::future::ready(())
    };
    assert!(pod_cloudflare::ws::serve_visitor(&request, reader, writer, visit, &Metrics::new()).await.is_err());
    assert!(!called.get());
}
