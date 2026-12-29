mod support;

use pod_core::{BoxFuture, BoxedIo, Event, NoEvents};
use pod_session::{Ask, End, OsEntropy, Role, Settings, client, far, keep::Keeper, resume};
use pod_ways::{Door, Facts, Miss, Road, Serving, Shared, Stand, Ways};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, copy_bidirectional, duplex};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, sleep, timeout};

const PIPE: usize = 32 * 1024;
const SIZE: usize = 16 << 20;
const LINES: usize = 600;

struct Carrier {
    facts: Facts,
    up: watch::Sender<bool>,
    incoming: Mutex<Option<mpsc::UnboundedSender<DuplexStream>>>,
}

impl Carrier {
    fn new(id: &str, cost: u32, rescue: bool) -> Arc<Self> {
        Arc::new(Self {
            facts: support::facts(id, cost, rescue),
            up: watch::channel(true).0,
            incoming: Mutex::default(),
        })
    }
    async fn cut(&self) {
        self.up.send_replace(false);
        assert!(matches!(self.link().await, Err(Miss::Again(_))));
    }
}

impl Road for Carrier {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            let (client, far) = duplex(PIPE);
            let incoming = self.incoming.lock().unwrap();
            if *self.up.borrow() && incoming.as_ref().is_some_and(|tx| tx.send(far).is_ok()) {
                Ok(Box::new(client) as BoxedIo)
            } else {
                Err(Miss::Again("The carrier is down.".into()))
            }
        })
    }
}

async fn serve(link: DuplexStream, shared: Arc<Shared>) {
    let Ok(accepted) = far::accept(link, Role::NODE, shared.settings, &shared.keeper.sessions, &mut OsEntropy).await
    else {
        return;
    };
    if accepted.established().resumed {
        shared.keeper.run_resumed(accepted).await.unwrap();
    } else {
        let target = (shared.open)().await.unwrap();
        shared.keeper.run_new(accepted, target).await;
    }
}
impl Door for Carrier {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn listen(&self, shared: Arc<Shared>) -> BoxFuture<'_, Result<Serving<'_>, String>> {
        Box::pin(async move {
            let (tx, mut rx) = mpsc::unbounded_channel::<DuplexStream>();
            *self.incoming.lock().unwrap() = Some(tx);
            let service = async move {
                let mut jobs = JoinSet::new();
                loop {
                    tokio::select! {
                        incoming = rx.recv() => {
                            let Some(mut client) = incoming else {break};
                            let (mut bridge, far) = duplex(PIPE);
                            let mut up = self.up.subscribe();
                            jobs.spawn(async move {
                                tokio::select! {
                                    _ = copy_bidirectional(&mut client, &mut bridge) => {}
                                    _ = up.wait_for(|live| !*live) => {}
                                }
                            });
                            jobs.spawn(serve(far, shared.clone()));
                        }
                        Some(result) = jobs.join_next() => result.unwrap(),
                    }
                }
            };
            Ok(Box::pin(service) as Serving<'_>)
        })
    }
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
        budget: 0,
        open: Arc::new(move || {
            let (app, target) = duplex(PIPE);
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
    let (mut app, driver) = duplex(PIPE);
    let session = tokio::spawn(async move {
        let mut resumes = 0;
        let outcome = resume::run(
            client,
            driver,
            ways.connect(),
            |n| {
                if matches!(n, resume::Note::Resumed { .. }) {
                    resumes += 1;
                }
            },
            &mut OsEntropy,
        )
        .await;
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
            upload.write_all(&data[n * SIZE / LINES..(n + 1) * SIZE / LINES]).await.unwrap();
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
                copied.wait_for(|bytes| *bytes >= n * SIZE / LINES).await.unwrap();
                assert!(*copied.borrow() < SIZE);
                carriers[at].cut().await;
                if at == 2 {
                    sleep(Duration::from_secs(300)).await;
                    for c in &carriers {
                        assert!(matches!(c.link().await, Err(Miss::Again(_))));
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
