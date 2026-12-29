//! A voluntary move whose confirmation the link takes and loses, on a paused
//! clock. The client is on the new link then, and the far end on the old one.

use std::sync::Arc;
use std::time::Duration;

use pod_session::beside::Offer;
use pod_session::client;
use pod_session::keep::Keeper;
use pod_session::record::kind;
use pod_session::resume::{self, Next, Note, Roads};
use pod_session::{Ask, Ended, OsEntropy, Role, Settings, far};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

const PIPE: usize = 1 << 16;

/// A link to a far end of `keeper` that resumes a session.
fn resumed(keeper: &Arc<Keeper<DuplexStream>>) -> DuplexStream {
    let ((link, far_link), keeper) = (duplex(PIPE), keeper.clone());
    tokio::spawn(async move {
        let accepted = far::accept(far_link, Role::NODE, Settings::default(), &keeper.sessions, &mut OsEntropy).await;
        if let Ok(accepted) = accepted {
            let _ = keeper.run_resumed(accepted).await;
        }
    });
    link
}

/// `far` behind a link that takes the client's PING and each later record,
/// carries none of them, and ends 2 s later.
fn loses_the_confirmation(far: DuplexStream) -> DuplexStream {
    let (link, proxy) = duplex(PIPE);
    tokio::spawn(async move {
        let ((mut r, mut w), (mut down, mut up)) = (tokio::io::split(proxy), tokio::io::split(far));
        let upload = async {
            loop {
                let mut head = [0; 5];
                r.read_exact(&mut head).await.unwrap();
                if head[0] == kind::PING {
                    break sleep(Duration::from_secs(2)).await;
                }
                let mut body = vec![0; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize];
                r.read_exact(&mut body).await.unwrap();
                up.write_all(&head).await.unwrap();
                up.write_all(&body).await.unwrap();
            }
        };
        tokio::select! {
            () = upload => {}
            _ = tokio::io::copy(&mut down, &mut w) => {}
        }
    });
    link
}

/// The numbers of 16 bits from 0 on, each one time.
async fn numbers(mut from: impl AsyncReadExt + Unpin, count: u16) {
    for n in 0..count {
        assert_eq!(from.read_u16().await.unwrap(), n);
    }
}

async fn count_up(mut to: impl AsyncWriteExt + Unpin, count: u16) {
    for n in 0..count {
        to.write_u16(n).await.unwrap();
        sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_confirmation_lost_in_transit_loses_and_doubles_no_byte() {
    let settings = Settings::default();
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    let ((first, far_link), (end, target)) = (duplex(PIPE), duplex(PIPE));
    let server = keeper.clone();
    tokio::spawn(async move {
        let accepted = far::accept(far_link, Role::NODE, settings, &server.sessions, &mut OsEntropy).await.unwrap();
        server.run_new(accepted, end).await
    });
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let ((offers, rx), (tx, mut notes)) = (mpsc::channel(2), mpsc::unbounded_channel());
    let (end, app) = duplex(PIPE);
    let again = keeper.clone();
    tokio::spawn(async move {
        let connect = move |_: &Ended| std::future::ready(Next::Link(resumed(&again)));
        let note = |note| tx.send(note).unwrap();
        resume::run_with_offers(client, end, connect, note, &mut OsEntropy, Some(Roads::new(rx))).await
    });
    let ((app_r, app_w), (target_r, target_w)) = (tokio::io::split(app), tokio::io::split(target));
    let moves = async {
        sleep(Duration::from_secs(1)).await;
        offers.send(Offer::preferred(2, resumed(&keeper))).await.unwrap();
        offers.send(Offer::preferred(2, loses_the_confirmation(resumed(&keeper)))).await.unwrap();
        assert!(matches!(notes.recv().await, Some(Note::Moved { .. })));
        assert!(matches!(notes.recv().await, Some(Note::Lost { .. })));
        assert!(matches!(notes.recv().await, Some(Note::Resumed { .. })));
    };
    let bytes = async {
        tokio::join!(count_up(app_w, 2000), count_up(target_w, 2000), numbers(app_r, 2000), numbers(target_r, 2000))
    };
    timeout(Duration::from_secs(60), async { tokio::join!(moves, bytes) }).await.expect("each byte came");
}
