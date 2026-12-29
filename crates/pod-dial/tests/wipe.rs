//! The secrets of a dial are in no freed block of memory, and a target with a
//! connection that waits holds none. The binary has one test: each other test
//! frees blocks too.

use std::io::{Read as _, Write as _};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use pod_core::Event;
use pod_dial::{Config, Route, Target, event};
use pod_ws::Trust;

#[global_allocator]
static ALLOC: pod_testkit::freed::Scanning = pod_testkit::freed::Scanning;

const SECRET: &[u8] = b"a-made-up-secret";

/// A server that lets each connection wait. It never frees what it read, so a
/// block with the secret is one of the client.
fn server() -> std::net::SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for tcp in listener.incoming() {
            let mut tcp = tcp.unwrap();
            let head: &'static mut [u8] = Box::leak(vec![0; 16 * 1024].into_boxed_slice());
            let mut len = 0;
            while !head[..len].ends_with(b"\r\n\r\n") {
                len += tcp.read(&mut head[len..]).unwrap();
            }
            let secrets = head.windows(SECRET.len()).filter(|part| *part == SECRET).count();
            assert_eq!(secrets, if cfg!(unix) { 2 } else { 1 }, "each source gives its header");
            let name = b"Sec-WebSocket-Key: ";
            let start = head.windows(name.len()).position(|part| part == name).unwrap() + name.len();
            let key = std::str::from_utf8(&head[start..start + 24]).unwrap();
            let answer = pod_ws::server::switching_with(key, &[("X-Podportal-Dial", "lazy")]);
            tcp.write_all(&answer).unwrap();
            // Open until the client ends it.
            std::thread::spawn(move || while tcp.read(&mut [0; 64]).is_ok_and(|n| n > 0) {});
        }
    });
    at
}

#[test]
fn no_secret_stays_in_memory_after_a_dial() {
    pod_testkit::need_loopback!();
    let dir = pod_testkit::host::socket_dir("pod-dial-wipe");
    let _ = std::fs::remove_dir_all(&dir);
    pod_core::files::private_dir(&dir).unwrap();
    let mut file = pod_core::files::create_new_private(&dir.join("token")).unwrap();
    file.write_all(SECRET).unwrap();
    // An escape: a reader of JSON keeps such a text in a buffer of its own.
    let out = r#"{"headers": {"Cookie": "a=\"1\"; b=a-made-up-secret"}}"#;
    std::fs::write(dir.join("out"), out).unwrap();
    let command = r#", "command": {"run": ["/bin/sh", "-c", "while read -r l; do printf %s \"$l\"; done < out; echo"], "headers": ["Cookie"]}"#;
    std::fs::write(dir.join("out"), format!("{out}\n")).unwrap();
    let json = format!(
        r#"{{"url": "ws://{}/ws", "headers": {{"X-Token": {{"file": "token"}}}}{}}}"#,
        server(),
        if cfg!(unix) { command } else { "" }
    );
    let ((), found) = pod_testkit::freed::scan(SECRET, || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let (tell, told) = mpsc::channel();
            let config = Config::parse(json.as_bytes(), &dir).unwrap();
            let provider = Arc::new(pod_tls::crypto::ring_classical());
            let tls = pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-dial")));
            let settings = pod_proxy::Settings::new("pod-dial", pod_proxy::ProxyChoice::Direct);
            let dialer = pod_proxy::Dialer::new(settings, Arc::new(pod_proxy::resolve::System::new()));
            let way = pod_ws::Way::new(Arc::new(tls), Arc::new(dialer), "pod-dial/test");
            let events = Arc::new(move |event: Event| drop(tell.send(event)));
            let route = Route {
                events,
                variables: Arc::new(|name: &str| std::env::var_os(name)),
                ..Route::new(way, Trust::Default)
            };
            let target = Target::new(Arc::new(config), "vm", route).unwrap();
            let held = target.hold();
            let waits = async {
                loop {
                    match told.try_recv() {
                        Ok(event) if event.kind == event::WAITING => break,
                        Ok(event) => assert_eq!(event.kind, event::PROXY, "{event}"),
                        Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
                    }
                }
            };
            tokio::time::timeout(Duration::from_secs(20), waits).await.expect("a connection waits");
            let stream = target.open().await.unwrap();
            // Each block that the target, the task and the stream hold is freed,
            // and searched, before the scope ends.
            drop((stream, held, target));
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(found.expect("the allocator of the test").blocks, 0, "{found:?}");
}
