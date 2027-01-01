mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, NoEvents};
use pod_session::pipe::{self, Pipe};
use pod_session::{Hello, Nonce, Record, Role, probe};
use pod_ways::file::Rules;
use pod_ways::measure::{Bounds, Measurement, Permission};
use pod_ways::{Cause, Facts, Miss, Road, Ways};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{Instant, sleep};

const MS: Duration = Duration::from_millis(1);
type Peers = Arc<Mutex<Vec<Pipe>>>;

struct Fake {
    facts: Facts,
    silent: Peers,
}

fn hello(supports: bool) -> Vec<u8> {
    Record::Greeting(Hello {
        nonce: Nonce([0; 32]),
        role: Role::NODE,
        version: 1,
        features: if supports { vec![probe::FEATURE.into()] } else { Vec::new() },
    })
    .to_bytes()
    .unwrap()
}

async fn expect(peer: &mut Pipe, record: Record) {
    let expected = record.to_bytes().unwrap();
    let mut got = vec![0; expected.len()];
    peer.read_exact(&mut got).await.unwrap();
    assert_eq!(got, expected);
}

async fn reply(mut peer: Pipe) {
    peer.write_all(&hello(true)).await.unwrap();
    for (value, delay) in [(1, 8), (2, 2), (3, 4)] {
        expect(&mut peer, Record::Ping { value }).await;
        sleep(MS * delay).await;
        peer.write_all(&Record::Pong { value, offset: 0 }.to_bytes().unwrap()).await.unwrap();
    }
    expect(&mut peer, Record::Data { offset: 0, bytes: vec![0x5a; 100] }).await;
    sleep(MS * 10).await;
    peer.write_all(&Record::Ack { offset: 100 }.to_bytes().unwrap()).await.unwrap();
    expect(&mut peer, Record::Ping { value: 4 }).await;
    sleep(MS * 20).await;
    peer.write_all(&Record::Data { offset: 0, bytes: vec![0x5a; 100] }.to_bytes().unwrap()).await.unwrap();
}

impl Road for Fake {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            let (link, mut peer) = pipe::pair(4096);
            match self.facts.id.as_str() {
                "silent" | "queued" => self.silent.lock().unwrap().push(peer),
                "refused" => return Err(Miss::Again(Cause::Refused, "operator\nrefused".into())),
                "no echo" => {
                    peer.write_all(&hello(true)).await.unwrap();
                    self.silent.lock().unwrap().push(peer);
                }
                "old" | "metered" => {
                    peer.write_all(&hello(false)).await.unwrap();
                    self.silent.lock().unwrap().push(peer);
                }
                "slow" => {
                    sleep(MS * 15).await;
                    tokio::spawn(reply(peer));
                }
                _ => panic!("excluded road dialled"),
            }
            Ok(Box::new(link) as BoxedIo)
        })
    }
}

fn inventory(ids: &[&str]) -> Vec<Facts> {
    ids.iter().map(|id| Facts { public: *id == "public", ..support::facts(id, 1, false) }).collect()
}

fn build(rules: &str, ids: &[&str], peers: &Peers) -> Ways {
    let facts = inventory(ids);
    Rules::parse(rules, &facts).unwrap().ways(
        &facts,
        |facts| {
            assert!(facts.id != "forbidden" && facts.id != "public");
            (facts.id != "disabled").then(|| Arc::new(Fake { facts, silent: peers.clone() }) as Arc<dyn Road>)
        },
        Arc::new(NoEvents),
    )
}

fn road<'a>(rows: &'a [Measurement], id: &str) -> &'a Measurement {
    rows.iter().find(|row| row.id == id).unwrap()
}

#[tokio::test(start_paused = true)]
async fn rules_times_rates_and_the_words_of_the_road() {
    let ways = build(
        r#"{"forbid":["forbidden"],"public":false,"rescue_only":["slow"]}"#,
        &["silent", "old", "slow", "refused", "forbidden", "public", "disabled"],
        &Peers::default(),
    );
    let start = Instant::now();
    let rows = ways.measure(Bounds { per_road: MS * 100, rate_bytes: 100, ..Bounds::default() }).await;
    assert_eq!(rows.len(), 7);
    assert_eq!(start.elapsed(), MS * 100);
    let slow = road(&rows, "slow");
    assert_eq!(slow.permission, Permission::RescueOnly);
    assert_eq!((slow.connected, slow.median, slow.worst), (Some(MS * 15), Some(MS * 4), Some(MS * 8)));
    assert_eq!((slow.upload_bytes_per_sec, slow.download_bytes_per_sec), (Some(10000.0), Some(5000.0)));
    assert_eq!(road(&rows, "old").echo_supported, Some(false));
    assert!(road(&rows, "old").median.is_none());
    let silent = road(&rows, "silent");
    assert!(silent.connected.is_none());
    assert_eq!(silent.failure.as_ref().unwrap().cause, Cause::Offline);
    let refused = road(&rows, "refused");
    let failure = refused.failure.as_ref().unwrap();
    assert_eq!((failure.cause, failure.words.as_str()), (Cause::Refused, "operator\nrefused"));
    assert_eq!(refused.to_string().lines().count(), 1);
    assert_eq!(road(&rows, "forbidden").permission, Permission::Forbidden);
    for id in ["public", "disabled"] {
        assert_eq!(road(&rows, id).permission, Permission::Off);
    }
    #[cfg(feature = "serde")]
    {
        let json = serde_json::to_value(&rows).unwrap();
        assert!(json[0].get("connected").is_none());
        assert_eq!(rows, serde_json::from_value::<Vec<Measurement>>(json).unwrap());
    }
}

#[tokio::test(start_paused = true)]
async fn byte_limits_count_the_greeting_and_survive_checks() {
    let peers = Peers::default();
    let size = hello(false).len();
    let greetings = 1024_usize.div_ceil(size);
    let limit = greetings * size + 1;
    let ways = build(&format!(r#"{{"limits":{{"metered":{{"bytes":{limit}}}}}}}"#), &["metered"], &peers);
    for _ in 0..greetings {
        let good = ways.measure(Bounds::default()).await;
        assert_eq!(good[0].echo_supported, Some(false));
    }
    let exhausted = ways.measure(Bounds::default()).await;
    assert_eq!(exhausted[0].failure.as_ref().unwrap().cause, Cause::Config);
    assert!(exhausted[0].connected.is_none());
    let off = ways.measure(Bounds::default()).await;
    assert_eq!(off[0].permission, Permission::Off);
    assert_eq!(peers.lock().unwrap().len(), greetings + 1);

    let ways = build("{}", &["old", "metered"], &peers);
    let rows = ways.measure(Bounds { bytes: size as u64, parallel: 1, ..Bounds::default() }).await;
    assert_eq!(rows[0].echo_supported, Some(false));
    assert_eq!(rows[1].failure.as_ref().unwrap().cause, Cause::Config);
    assert_eq!(peers.lock().unwrap().len(), greetings + 2);
}

#[tokio::test(start_paused = true)]
async fn total_deadline_and_cancellation_release_only_the_started_links() {
    for cancel in [true, false] {
        let peers = Peers::default();
        let ways = build("{}", &["silent", "queued"], &peers);
        let start = Instant::now();
        let mut check = Box::pin(ways.measure(Bounds { total: MS * 20, parallel: 1, ..Bounds::default() }));
        if cancel {
            tokio::select! {
                _ = &mut check => panic!("the silent link completed"),
                () = sleep(MS) => {}
            }
            drop(check);
        } else {
            let rows = check.await;
            assert_eq!(start.elapsed(), MS * 20);
            assert!(rows.iter().all(|row| row.failure.is_some() && row.connected.is_none()));
        }
        let mut started = std::mem::take(&mut *peers.lock().unwrap());
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].read(&mut [0]).await.unwrap(), 0);
    }
}

#[tokio::test(start_paused = true)]
async fn a_greeting_limit_covers_the_dial_and_a_later_timeout_keeps_the_greeting() {
    let peers = Peers::default();
    let ways = build(r#"{"limits":{"slow":{"greeting_ms":7}}}"#, &["slow", "no echo"], &peers);
    let rows = ways.measure(Bounds { per_road: MS * 35, ..Bounds::default() }).await;
    assert_eq!(rows[0].failure.as_ref().unwrap().cause, Cause::Away);
    assert_eq!(rows[0].connected, None);
    let row = &rows[1];
    assert_eq!(row.echo_supported, Some(true));
    assert!(row.connected.is_some() && row.median.is_none() && row.upload_bytes_per_sec.is_none());
    assert_eq!(row.failure.as_ref().unwrap().cause, Cause::Offline);
    let mut peer = peers.lock().unwrap().pop().unwrap();
    expect(&mut peer, Record::Ping { value: 1 }).await;
    assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_late_poll_cannot_turn_an_expired_greeting_into_success() {
    for file in [false, true] {
        let peers = Peers::default();
        let rules = if file { r#"{"limits":{"silent":{"greeting_ms":7}}}"# } else { "{}" };
        let ways = build(rules, &["silent"], &peers);
        let total = if file { MS * 100 } else { MS * 7 };
        let mut check = Box::pin(ways.measure(Bounds { total, ..Bounds::default() }));
        tokio::select! {
            biased;
            _ = &mut check => panic!("the silent link completed"),
            () = std::future::ready(()) => {}
        }
        tokio::time::advance(MS * 15).await;
        let mut peer = peers.lock().unwrap().pop().unwrap();
        peer.write_all(&hello(false)).await.unwrap();
        let rows = check.await;
        assert!(rows[0].connected.is_none(), "{:?}", rows[0]);
        assert_eq!(rows[0].failure.as_ref().unwrap().cause, Cause::Offline);
    }
}
