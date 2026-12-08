//! An idle held link (T-110, A-C-08): the pings of the layer keep it, with
//! no loss and no new link. On a paused clock, a link holds for 15 minutes
//! with a ping each 25 s. Through a stand-in CONNECT proxy on the loopback,
//! a WebSocket link with short pings holds while idle, on its one proxied
//! connection, and then carries a frame each way.

mod support;

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_proxy::{Proxy, ProxyChoice};
use pod_session::held::frames;
use pod_session::held::upgrade::Upgrade;
use pod_session::held::ws::WsDial;
use pod_session::held::{self, Held};
use pod_session::resume::Note;
use pod_ws::url::WsUrl;
use support::{PIPE, Seen, far_end, server};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

/// Copy `from` into `to`, and count the bytes.
async fn counting<R, W>(mut from: R, mut to: W, count: Arc<AtomicU64>)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; 16 * 1024];
    while let Ok(n @ 1..) = from.read(&mut buf).await {
        count.fetch_add(n as u64, Ordering::SeqCst);
        if to.write_all(&buf[..n]).await.is_err() {
            return;
        }
    }
}

/// A link whose bytes each way are counted: the client's end, and the far
/// end's.
fn counted(up: Arc<AtomicU64>, down: Arc<AtomicU64>) -> (DuplexStream, DuplexStream) {
    let (client, near) = tokio::io::duplex(PIPE);
    let (far_near, far) = tokio::io::duplex(PIPE);
    let (near_r, near_w) = tokio::io::split(near);
    let (far_r, far_w) = tokio::io::split(far_near);
    tokio::spawn(counting(near_r, far_w, up));
    tokio::spawn(counting(far_r, near_w, down));
    (client, far)
}

/// One frame each way between the application and the target.
async fn one_frame_each_way(app: &mut DuplexStream, target: &mut DuplexStream) {
    let up = frames::frame(b"from the node");
    let down = frames::frame(b"from the server");
    app.write_all(&up).await.unwrap();
    target.write_all(&down).await.unwrap();
    let mut got = vec![0u8; up.len()];
    target.read_exact(&mut got).await.unwrap();
    assert_eq!(got, up);
    let mut got = vec![0u8; down.len()];
    app.read_exact(&mut got).await.unwrap();
    assert_eq!(got, down);
}

#[tokio::test(start_paused = true)]
async fn an_idle_link_with_pings_holds_for_15_minutes() {
    let settings = Held::settings();
    let (links_tx, links_rx) = mpsc::unbounded_channel();
    let (targets_tx, mut targets_rx) = mpsc::unbounded_channel();
    far_end(settings, links_rx, targets_tx);
    let (up, down) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
    let dials = Arc::new(AtomicUsize::new(0));
    let dial = {
        let (up, down, dials) = (up.clone(), down.clone(), dials.clone());
        move || {
            dials.fetch_add(1, Ordering::SeqCst);
            let (client, far) = counted(up.clone(), down.clone());
            let _ = links_tx.send(far);
            async move { Ok::<_, pod_core::Failure>(client) }
        }
    };
    let notes: Arc<Mutex<Vec<Note>>> = Arc::default();
    let note = {
        let notes = notes.clone();
        move |n: Note| notes.lock().unwrap().push(n)
    };
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let held_link = Held::default();
    let run = tokio::spawn(async move { held::run(&held_link, dial, app_end, note).await });
    let mut target = targets_rx.recv().await.unwrap();
    one_frame_each_way(&mut app, &mut target).await;

    let (up_before, down_before) = (up.load(Ordering::SeqCst), down.load(Ordering::SeqCst));
    tokio::time::sleep(Duration::from_secs(15 * 60)).await;
    let pinged = |count: &AtomicU64, before: u64| count.load(Ordering::SeqCst) - before;
    // A ping each 25 s each way: 36 in 15 minutes, a few bytes each.
    let (up_bytes, down_bytes) = (pinged(&up, up_before), pinged(&down, down_before));
    assert!(up_bytes >= 30 * 9 && down_bytes >= 30 * 9, "{up_bytes} bytes up, {down_bytes} down");
    one_frame_each_way(&mut app, &mut target).await;
    let notes = notes.lock().unwrap().clone();
    assert!(notes.iter().all(|n| !matches!(n, Note::Lost { .. })), "{notes:?}");
    assert_eq!(dials.load(Ordering::SeqCst), 1, "one link");
    run.abort();
}

/// A stand-in CONNECT proxy on the loopback: each `CONNECT host:port` gets
/// `200`, then the bytes go both ways. Its port, and the count of its
/// tunnels.
async fn connect_proxy() -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let tunnels = Arc::new(AtomicUsize::new(0));
    let count = tunnels.clone();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let count = count.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    if client.read_exact(&mut byte).await.is_err() {
                        return;
                    }
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).to_string();
                let Some(target) = head.strip_prefix("CONNECT ").and_then(|r| r.split(' ').next()) else { return };
                let Ok(mut upstream) = TcpStream::connect(target).await else { return };
                count.fetch_add(1, Ordering::SeqCst);
                if client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_ok() {
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                }
            });
        }
    });
    (port, tunnels)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_websocket_link_holds_through_a_connect_proxy() {
    let settings = pod_session::Settings {
        ping_every: Duration::from_millis(200),
        dead_after: Duration::from_millis(1500),
        ..Held::settings()
    };
    let seen = Arc::new(Seen::default());
    let (links_tx, links_rx) = mpsc::unbounded_channel();
    let (targets_tx, mut targets_rx) = mpsc::unbounded_channel();
    far_end(settings, links_rx, targets_tx);
    let port = server(seen.clone(), links_tx, 0, 1).await;
    let (proxy_port, tunnels) = connect_proxy().await;
    let proxy = Proxy::parse(&format!("http://127.0.0.1:{proxy_port}")).unwrap();
    let url = WsUrl::parse(&format!("ws://127.0.0.1:{port}/agent")).unwrap();
    // Windows has no `/bin/sh`: the command of the upgrade is `cmd` there.
    let (program, args) = if cfg!(windows) {
        ("cmd", vec!["/C".into(), "echo X-Node-Id: node-7& echo X-Node-Signature: sig-1".into()])
    } else {
        ("/bin/sh", vec!["-c".into(), "echo X-Node-Id: node-7; echo X-Node-Signature: sig-$$".into()])
    };
    let upgrade = Upgrade::none().command(program, args, &["X-Node-Id", "X-Node-Signature"]);
    let mut ws = WsDial::new(url, support::way_via(ProxyChoice::Via(proxy))).with_upgrade(upgrade);
    ws.cleartext = true;

    let notes: Arc<Mutex<Vec<Note>>> = Arc::default();
    let note = {
        let notes = notes.clone();
        move |n: Note| notes.lock().unwrap().push(n)
    };
    let held_link = Held { settings, ..Held::default() };
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let run = tokio::spawn(async move { held::run(&held_link, || ws.link(), app_end, note).await });
    let limit = Duration::from_secs(30);
    let mut target = tokio::time::timeout(limit, targets_rx.recv()).await.unwrap().unwrap();
    // Idle for 15 intervals of the ping.
    tokio::time::sleep(Duration::from_secs(3)).await;
    tokio::time::timeout(limit, one_frame_each_way(&mut app, &mut target)).await.unwrap();
    let notes = notes.lock().unwrap().clone();
    assert!(notes.iter().all(|n| !matches!(n, Note::Lost { .. })), "{notes:?}");
    assert_eq!(tunnels.load(Ordering::SeqCst), 1, "one tunnel through the proxy");
    assert_eq!(seen.upgrades.load(Ordering::SeqCst), 1, "one upgrade");
    run.abort();
}
