mod support;

use pod_core::{Event, NoEvents};
use pod_session::pipe;
use pod_session::{Ask, End, OsEntropy, Settings, client, keep::Keeper, resume};
use pod_ways::{Door, Miss, Road, Shared, Stand, Ways};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

use tokio::time::{MissedTickBehavior, interval, sleep, timeout};

#[path = "support/carrier.rs"]
mod carrier;
#[path = "support/stops.rs"]
mod stops;
use carrier::{Carrier, PIPE};
use stops::Stops;
const SIZE: usize = 16 << 20;
const LINES: usize = 600;

/// The bytes of the upload before the line `n`. In `u64`: the product is past
/// a `usize` of 32 bits.
fn upto(n: usize) -> usize {
    (n as u64 * SIZE as u64 / LINES as u64) as usize
}

// The numbered output and the upload use opposite sides of the same session.
#[tokio::test(start_paused = true)]
async fn three_cuts_one_return_and_one_application_start() {
    timeout(Duration::from_secs(580), transfer()).await.expect("the transfer completed before the session deadline");
}

async fn transfer() {
    let carriers = [Carrier::new("one", 1, false), Carrier::new("two", 2, false), Carrier::new("three", 3, true)];
    let settings = Settings::default().on_the_pair();
    let (targets, mut target_rx) = mpsc::unbounded_channel();
    let shared = Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline)),
        settings,
        budget: 64 << 20,
        open: Arc::new(move |admit| {
            assert!(admit());
            let (app, target) = pipe::pair(PIPE);
            targets.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    let stand = Stand::start(carriers.iter().map(|c| c.clone() as Arc<dyn Door>).collect(), shared, Arc::new(NoEvents));
    assert!(stand.ready().await);
    let choices = Arc::new(Mutex::new(Vec::new()));
    let seen = choices.clone();
    let ways = Ways::new(
        carriers.iter().map(|c| c.clone() as Arc<dyn Road>).collect(),
        &[],
        Arc::new(move |e: Event| {
            if e.kind == "way.took" {
                seen.lock().unwrap().push(e.text);
            }
        }),
    );
    let first = ways.link().await.unwrap();
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (mut app, driver) = pipe::pair(PIPE);
    let session = tokio::spawn(async move {
        let mut resumes = 0;
        let count = |n| {
            if matches!(n, resume::Note::Resumed { .. }) {
                resumes += 1;
            }
        };
        let outcome = ways.carry(client, driver, count, &mut OsEntropy).await;
        (outcome, resumes)
    });
    let mut target = target_rx.recv().await.unwrap();
    let data: Vec<_> = (0..SIZE).map(|n| ((n ^ (n >> 7) ^ (n >> 16)) & 255) as u8).collect();
    let (mut source, mut output) = tokio::io::split(&mut target);
    let (mut lines, mut upload) = tokio::io::split(&mut app);
    let send_lines = async {
        let mut clock = interval(Duration::from_millis(10));
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        for n in 0..LINES {
            clock.tick().await;
            output.write_all(format!("{n:03}\n").as_bytes()).await.unwrap();
        }
    };
    let send_file = async {
        let mut clock = interval(Duration::from_millis(10));
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        for n in 0..LINES {
            clock.tick().await;
            upload.write_all(&data[upto(n)..upto(n + 1)]).await.unwrap();
        }
    };
    let (progress, mut copied) = watch::channel(0usize);
    let verify_file = async {
        let mut offset = 0;
        let mut buf = [0u8; 16 * 1024];
        while offset < SIZE {
            let n = source.read(&mut buf).await.unwrap();
            assert!(n > 0);
            assert_eq!(&buf[..n], &data[offset..offset + n]);
            offset += n;
            progress.send_replace(offset);
        }
    };
    let receive_lines = async {
        for n in 0..LINES {
            let mut line = [0; 4];
            lines.read_exact(&mut line).await.unwrap();
            assert_eq!(&line, format!("{n:03}\n").as_bytes());
            if let Some(at) = [100, 200, 300].iter().position(|cut| *cut == n) {
                copied.wait_for(|bytes| *bytes >= upto(n)).await.unwrap();
                assert!(*copied.borrow() < SIZE);
                carriers[at].cut().await;
                if at == 2 {
                    sleep(Duration::from_secs(300)).await;
                    for c in &carriers {
                        assert!(matches!(c.link().await, Err(Miss::Again(..))));
                    }
                    carriers[1].up.send_replace(true);
                }
            }
        }
    };
    tokio::join!(send_lines, send_file, verify_file, receive_lines);
    tokio::try_join!(output.shutdown(), upload.shutdown()).unwrap();
    let (mut extra_file, mut extra_lines) = (Vec::new(), Vec::new());
    tokio::try_join!(source.read_to_end(&mut extra_file), lines.read_to_end(&mut extra_lines)).unwrap();
    assert!(extra_file.is_empty() && extra_lines.is_empty());
    let (outcome, resumes) = session.await.unwrap();
    assert!(
        matches!(outcome,client::Outcome::Layer(ref ended) if matches!(ended.end,End::Closed(_)|End::LocalEnd)),
        "{outcome:?}"
    );
    assert_eq!(resumes, 3);
    assert!(target_rx.try_recv().is_err());
    let events = choices.lock().unwrap().clone();
    assert_eq!(events.len(), 4);
    for (line, id) in events.iter().zip(["one", "two", "three", "two"]) {
        assert!(line.starts_with(&format!("Road {id}.")), "{line}");
    }
    stand.stop().await;
}

/// The owner stops the pair of one door. The client of a session on another one
/// hears why at its resume, while that door stands; no new session opens.
#[tokio::test(start_paused = true)]
async fn a_stop_of_the_pair_ends_the_sessions_of_the_other_doors() {
    let settings = Settings::default().on_the_pair();
    let (targets, mut target_rx) = mpsc::unbounded_channel();
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    let shared = Shared {
        keeper: keeper.clone(),
        settings,
        budget: 64 << 20,
        open: Arc::new(move |admit| {
            assert!(admit());
            let (app, target) = pipe::pair(PIPE);
            targets.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    let (pair, other) = (Stops::new("pair"), Carrier::new("other", 1, false));
    let stand = Stand::start(vec![pair.clone(), other.clone()], shared, Arc::new(NoEvents));
    assert!(stand.ready().await);
    let ways = Arc::new(Ways::new(vec![other.clone()], &[], Arc::new(NoEvents)));
    let client = client::start(ways.link().await.unwrap(), Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (_app, driver) = pipe::pair(PIPE);
    let runner = ways.clone();
    let session = tokio::spawn(async move { runner.carry(client, driver, |_| {}, &mut OsEntropy).await });
    let mut target = target_rx.recv().await.unwrap();
    sleep(Duration::from_secs(1)).await;
    pair.stop.notify_one();
    let outcome = timeout(Duration::from_secs(5), session).await.expect("the session ends").unwrap();
    let why = "the owner stopped the pair of the node";
    let heard =
        matches!(&outcome, client::Outcome::Layer(ended) if matches!(&ended.end, End::Closed(said) if said == why));
    assert!(heard, "{outcome:?}");
    assert_eq!((target.read(&mut [0]).await.unwrap(), keeper.kept()), (0, 0));
    // The door still stands: a new session gets no target.
    let link = ways.link().await.expect("the door stands for the last words");
    let _refused = client::start(link, Ask::New, settings, &mut OsEntropy).await;
    timeout(Duration::from_secs(5), stand.stopped()).await.expect("each door closes");
    assert!(target_rx.try_recv().is_err());
    assert!(matches!(ways.link().await, Err(Miss::Again(..))), "the other door closed");
}
