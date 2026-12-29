//! A single target sends numbered lines and echoes the payload on each road.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_session::beside::Offer;
use pod_session::client::{self, Outcome};
use pod_session::keep::Keeper;
use pod_session::resume::{self, Next, Note};
use pod_session::{Ask, End, Ended, OsEntropy, Role, Settings, far};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};

const BLOCK: usize = 64 * 1024;
const COUNT: usize = 1024;

async fn echo(mut target: DuplexStream) {
    let mut buf = vec![0; BLOCK];
    for n in 0..COUNT {
        target.read_exact(&mut buf).await.unwrap();
        target.write_all(format!("{n}\n").as_bytes()).await.unwrap();
        target.write_all(&buf).await.unwrap();
    }
    target.shutdown().await.unwrap();
}

async fn road(
    slow: bool,
    settings: Settings,
    keeper: Arc<Keeper<DuplexStream>>,
    opens: Arc<AtomicUsize>,
) -> (SocketAddr, broadcast::Sender<()>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let at = listener.local_addr().unwrap();
    let (cut, _) = broadcast::channel(1);
    let cuts = cut.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            stream.set_nodelay(true).unwrap();
            let (link, bridge) = tokio::io::duplex(BLOCK);
            let (mut from, mut to) = stream.into_split();
            let (mut down, mut up) = tokio::io::split(bridge);
            let mut stop = cuts.subscribe();
            tokio::spawn(async move {
                let upload = async {
                    let mut buf = vec![0; BLOCK];
                    loop {
                        let n = from.read(&mut buf).await?;
                        if n == 0 {
                            return Ok::<_, std::io::Error>(());
                        }
                        if slow {
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                        up.write_all(&buf[..n]).await?;
                    }
                };
                tokio::select! {
                    _ = upload => (),
                    _ = tokio::io::copy(&mut down, &mut to) => (),
                    _ = stop.recv() => (),
                }
            });
            let (keeper, opens) = (keeper.clone(), opens.clone());
            tokio::spawn(async move {
                far::serve(link, Role::NODE, settings, &keeper, usize::MAX, || async {
                    opens.fetch_add(1, Ordering::SeqCst);
                    let (app, target) = tokio::io::duplex(BLOCK);
                    tokio::spawn(echo(target));
                    Ok(app)
                })
                .await;
            });
        }
    });
    (at, cut)
}

async fn dial(at: SocketAddr) -> TcpStream {
    let link = TcpStream::connect(at).await.unwrap();
    link.set_nodelay(true).unwrap();
    link
}

fn block(n: usize) -> Vec<u8> {
    (0..BLOCK).map(|i| (i ^ (i >> 8) ^ n ^ (n >> 8)) as u8).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn lines_and_64_mib_echo_cross_both_changes() {
    pod_testkit::need_loopback!();
    tokio::time::timeout(Duration::from_secs(120), transfer()).await.expect("the transfer finished");
}

async fn transfer() {
    let settings = Settings { move_bytes: 0, half_close: true, ..Settings::default() };
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    let opens = Arc::new(AtomicUsize::new(0));
    let (slow, _up) = road(true, settings, keeper.clone(), opens.clone()).await;
    let (fast, cut) = road(false, settings, keeper, opens.clone()).await;
    let client = client::start(dial(slow).await, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (tx, rx) = mpsc::channel(2);
    let (notes, mut events) = mpsc::unbounded_channel();
    let (end, app) = tokio::io::duplex(BLOCK);
    let (mut r, mut w) = tokio::io::split(app);
    let session = tokio::spawn(async move {
        let connect = move |_: &Ended| async move { Next::Link(dial(slow).await) };
        let roads = Some(resume::Roads::new(rx));
        resume::run_with_offers(client, end, connect, |n| notes.send(n).unwrap(), &mut OsEntropy, roads).await
    });
    let writer = tokio::spawn(async move {
        for n in 0..COUNT {
            w.write_all(&block(n)).await.unwrap();
        }
        w.shutdown().await.unwrap();
    });
    let mut buf = vec![0; BLOCK];
    for n in 0..COUNT {
        let line = format!("{n}\n");
        r.read_exact(&mut buf[..line.len()]).await.unwrap();
        assert_eq!(&buf[..line.len()], line.as_bytes());
        r.read_exact(&mut buf).await.unwrap();
        assert!(buf == block(n), "echo of block {n}");
        if n == 64 {
            for _ in 0..2 {
                tx.send(Offer::preferred(2, dial(fast).await)).await.unwrap();
            }
            assert!(matches!(events.recv().await, Some(Note::Moved { .. })));
        }
        if n == 800 {
            cut.send(()).unwrap();
            assert!(matches!(events.recv().await, Some(Note::Lost { .. })));
            assert!(matches!(events.recv().await, Some(Note::Resumed { .. })));
        }
    }
    assert_eq!(r.read(&mut buf).await.unwrap(), 0);
    writer.await.unwrap();
    assert!(matches!(session.await.unwrap(), Outcome::Layer(e) if matches!(e.end, End::LocalEnd | End::Closed(_))));
    assert_eq!(opens.load(Ordering::SeqCst), 1);
}
