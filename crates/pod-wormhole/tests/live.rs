//! Two ends of one code meet at each public mailbox (the services of the kind
//! `mailbox` of `pod-services`), and pair through the topic of a code at each
//! public MQTT broker (the kind `mqtt-broker`): a short run, from a GitHub
//! runner, through `HTTPS_PROXY` where the way is set for it. Each end agrees
//! the key, checks the other's version and moves a message. The code is a
//! test's: the mailbox and the broker see ciphertext. Live: `cargo test -p
//! pod-wormhole --test live -- --ignored`.

mod harness;

use std::time::Duration;

use pod_wormhole::mailbox::Mood;
use pod_wormhole::{Config, Ends, joined, opened};
use pod_ws::url::WsUrl;
use serde_json::json;

#[tokio::test]
#[ignore = "live: the public magic-wormhole mailboxes"]
async fn two_ends_meet_at_each_public_mailbox() {
    let urls: Vec<String> =
        pod_services::of_kind("mailbox").filter_map(|s| s.endpoint("mailbox")).map(|e| e.url()).collect();
    assert!(!urls.is_empty(), "the catalog lists no mailbox");
    for url in urls {
        let url = WsUrl::parse(&url).unwrap();
        let shown = url.shown();
        let config = Config::new(harness::APPID, "pod-wormhole-live", "0.0.0", harness::live_way());
        let ends = Ends { mailboxes: vec![url], config };
        let versions = json!({ "live": 1 });
        let (mut giver, code) = opened(&ends, versions.clone()).await.unwrap_or_else(|e| panic!("{shown}: {e}"));
        let mut taker = joined(&ends, &code, versions.clone(), Duration::from_secs(20)).await.expect("the taker");
        assert!(giver.agree(Duration::from_secs(60)).await.unwrap(), "{shown}");
        assert_eq!(giver.confirm(Duration::from_secs(60)).await.unwrap(), versions, "{shown}");
        assert_eq!(taker.confirm(Duration::from_secs(60)).await.unwrap(), versions, "{shown}");
        giver.send(b"from the giver").await.unwrap();
        assert_eq!(taker.receive(Duration::from_secs(60)).await.unwrap(), b"from the giver", "{shown}");
        giver.close(Mood::Happy).await;
        taker.close(Mood::Happy).await;
        eprintln!("{shown}: two ends met by a code");
    }
}

/// Two ends of one code pair through the topic of the code at each public
/// MQTT broker (the services of the kind `mqtt-broker`), with its public
/// login where it has one: the key agreed, the versions checked and a
/// message each way. Each broker alone, so that each one is proven.
#[tokio::test]
#[ignore = "live: the public MQTT brokers"]
async fn two_ends_meet_at_each_public_broker() {
    use pod_wormhole::mqtt::{self, Brokers, Login, Point};

    let brokers: Vec<&pod_services::Service> = pod_services::of_kind("mqtt-broker").collect();
    assert!(!brokers.is_empty(), "the catalog lists no broker");
    let mut failed = Vec::new();
    for service in brokers {
        let endpoint = service.endpoint("broker").expect("the endpoint broker");
        let url = WsUrl::parse(&endpoint.url()).unwrap();
        let login = service.text("user").zip(service.text("password"));
        let login = login.map(|(user, password)| Login { user: user.into(), password: password.into() });
        let config = Config::new(harness::APPID, "pod-wormhole-live", "0.0.0", harness::live_way());
        let ends = Brokers::new(vec![Point { url: url.clone(), login }], config);
        let versions = json!({ "live": 1 });
        let shown = url.shown();
        let run = async {
            let (mut giver, code) = mqtt::opened(&ends, versions.clone()).await?;
            let wait = Duration::from_secs(60);
            let (taker, heard) = tokio::join!(mqtt::joined(&ends, &code, versions.clone(), wait), giver.agree(wait));
            let (mut taker, heard) = (taker?, heard?);
            assert!(heard, "{shown}: the giver heard the taker");
            assert_eq!(giver.confirm(wait).await?, versions, "{shown}");
            assert_eq!(taker.confirm(wait).await?, versions, "{shown}");
            giver.send(b"from the giver").await?;
            assert_eq!(taker.receive(wait).await?, b"from the giver", "{shown}");
            taker.send(b"from the taker").await?;
            assert_eq!(giver.receive(wait).await?, b"from the taker", "{shown}");
            giver.close(Mood::Happy).await;
            taker.close(Mood::Happy).await;
            Ok::<_, pod_wormhole::Failed>(())
        };
        match run.await {
            Ok(()) => eprintln!("{shown} ({}): two ends paired through a topic", service.id()),
            Err(why) => {
                eprintln!("{shown} ({}): {why}", service.id());
                failed.push(format!("{}: {why}", service.id()));
            }
        }
    }
    assert!(failed.is_empty(), "the brokers that failed: {failed:?}");
}

/// Two ends of one code pair through the tag of the code at each public
/// Nostr relay (the services of the kind `nostr-relay`), each with a key of
/// its own for the pairing: the key agreed, the versions checked and a
/// message each way. Each relay alone, so that each one is proven.
#[tokio::test]
#[ignore = "live: the public Nostr relays"]
async fn two_ends_meet_at_each_public_nostr_relay() {
    use pod_wormhole::nostr::{self, Relays};

    let relays: Vec<&pod_services::Service> = pod_services::of_kind("nostr-relay").collect();
    assert!(relays.len() >= 2, "the catalog lists fewer than two relays");
    let mut failed = Vec::new();
    for service in relays {
        let endpoint = service.endpoint("relay").expect("the endpoint relay");
        let url = WsUrl::parse(&endpoint.url()).unwrap();
        let config = Config::new(harness::APPID, "pod-wormhole-live", "0.0.0", harness::live_way());
        let ends = Relays::new(vec![url.clone()], config);
        let versions = json!({ "live": 1 });
        let shown = url.shown();
        let run = async {
            let (mut giver, code) = nostr::opened(&ends, versions.clone()).await?;
            let wait = Duration::from_secs(60);
            let (taker, heard) = tokio::join!(nostr::joined(&ends, &code, versions.clone(), wait), giver.agree(wait));
            let (mut taker, heard) = (taker?, heard?);
            assert!(heard, "{shown}: the giver heard the taker");
            assert_eq!(giver.confirm(wait).await?, versions, "{shown}");
            assert_eq!(taker.confirm(wait).await?, versions, "{shown}");
            giver.send(b"from the giver").await?;
            assert_eq!(taker.receive(wait).await?, b"from the giver", "{shown}");
            taker.send(b"from the taker").await?;
            assert_eq!(giver.receive(wait).await?, b"from the taker", "{shown}");
            giver.close(Mood::Happy).await;
            taker.close(Mood::Happy).await;
            Ok::<_, pod_wormhole::Failed>(())
        };
        match run.await {
            Ok(()) => eprintln!("{shown} ({}): two ends paired through a tag", service.id()),
            Err(why) => {
                eprintln!("{shown} ({}): {why}", service.id());
                failed.push(format!("{}: {why}", service.id()));
            }
        }
    }
    assert!(failed.is_empty(), "the relays that failed: {failed:?}");
}

/// Two ends of one code pair through the swarm of the code at each public
/// WebTorrent tracker (the services of the kind `webtorrent-tracker`), each
/// with a `peer_id` of its own for the pairing: the key agreed, the
/// versions checked and messages each way, the giver's last word delivered
/// at its close. Each end reads while the other does, as the giver speaks
/// only in an answer to an offer. Each tracker alone, so that each one is
/// proven.
#[tokio::test]
#[ignore = "live: the public WebTorrent trackers"]
async fn two_ends_meet_at_each_public_webtorrent_tracker() {
    use pod_wormhole::tracker::{self, Trackers};

    let trackers: Vec<&pod_services::Service> = pod_services::of_kind("webtorrent-tracker").collect();
    assert!(trackers.len() >= 2, "the catalog lists fewer than two trackers");
    let mut failed = Vec::new();
    for service in trackers {
        let endpoint = service.endpoint("tracker").expect("the endpoint tracker");
        let url = WsUrl::parse(&endpoint.url()).unwrap();
        let config = Config::new(harness::APPID, "pod-wormhole-live", "0.0.0", harness::live_way());
        let ends = Trackers::new(vec![url.clone()], config);
        let versions = json!({ "live": 1 });
        let shown = url.shown();
        let run = async {
            let (mut giver, code) = tracker::opened(&ends, versions.clone()).await?;
            let wait = Duration::from_secs(60);
            let (taker, heard) = tokio::join!(tracker::joined(&ends, &code, versions.clone(), wait), giver.agree(wait));
            let (mut taker, heard) = (taker?, heard?);
            assert!(heard, "{shown}: the giver heard the taker");
            let (mine, theirs) = tokio::join!(giver.confirm(wait), taker.confirm(wait));
            assert_eq!((mine?, theirs?), (versions.clone(), versions.clone()), "{shown}");
            giver.send(b"from the giver").await?;
            let taker_side = async {
                let heard = taker.receive(wait).await?;
                taker.send(b"from the taker").await?;
                Ok::<_, pod_wormhole::Failed>(heard)
            };
            let (heard_giver, heard_taker) = tokio::join!(taker_side, giver.receive(wait));
            assert_eq!(heard_giver?, b"from the giver", "{shown}");
            assert_eq!(heard_taker?, b"from the taker", "{shown}");
            giver.send(b"the last word").await?;
            let taker_side = async {
                let last = taker.receive(wait).await;
                taker.close(Mood::Happy).await;
                last
            };
            let (last, ()) = tokio::join!(taker_side, giver.close(Mood::Happy));
            assert_eq!(last?, b"the last word", "{shown}");
            Ok::<_, pod_wormhole::Failed>(())
        };
        match run.await {
            Ok(()) => eprintln!("{shown} ({}): two ends paired through a swarm", service.id()),
            Err(why) => {
                eprintln!("{shown} ({}): {why}", service.id());
                failed.push(format!("{}: {why}", service.id()));
            }
        }
    }
    assert!(failed.is_empty(), "the trackers that failed: {failed:?}");
}

/// Two ends of one code pair through the topic of the code at each public
/// ntfy server (the services of the kind `ntfy-server`), on HTTP/2 (one
/// connection for the stream and the POSTs) and on HTTP/1.1 (the polls and
/// the POSTs in turns): the key agreed, the versions checked and a message
/// each way. Each server and each form alone, so that each one is proven.
/// A pairing posts seven messages; ntfy.sh takes 250 a day from one
/// address.
#[tokio::test]
#[ignore = "live: the public ntfy servers"]
async fn two_ends_meet_at_each_public_ntfy_server() {
    use pod_wormhole::ntfy::{self, Point, Servers};

    let servers: Vec<&pod_services::Service> = pod_services::of_kind("ntfy-server").collect();
    assert!(!servers.is_empty(), "the catalog lists no ntfy server");
    let (mut paired, mut failed) = (0, Vec::new());
    for service in servers {
        let endpoint = service.endpoint("server").expect("the endpoint server");
        let point = Point::parse(&endpoint.url()).unwrap();
        for h2 in [true, false] {
            let config = Config::new(harness::APPID, "pod-wormhole-live", "0.0.0", harness::live_way());
            let ends = Servers { h2, ..Servers::new(vec![point.clone()], config) };
            let versions = json!({ "live": 1 });
            let shown = format!("{} ({})", point.shown(), if h2 { "HTTP/2 offered" } else { "HTTP/1.1" });
            let run = async {
                let (mut giver, code) = ntfy::opened(&ends, versions.clone()).await?;
                let wait = Duration::from_secs(60);
                let (taker, heard) =
                    tokio::join!(ntfy::joined(&ends, &code, versions.clone(), wait), giver.agree(wait));
                let (mut taker, heard) = (taker?, heard?);
                assert!(heard, "{shown}: the giver heard the taker");
                let (mine, theirs) = tokio::join!(giver.confirm(wait), taker.confirm(wait));
                assert_eq!((mine?, theirs?), (versions.clone(), versions.clone()), "{shown}");
                giver.send(b"from the giver").await?;
                assert_eq!(taker.receive(wait).await?, b"from the giver", "{shown}");
                taker.send(b"from the taker").await?;
                assert_eq!(giver.receive(wait).await?, b"from the taker", "{shown}");
                tokio::join!(giver.close(Mood::Happy), taker.close(Mood::Happy));
                Ok::<_, pod_wormhole::Failed>(())
            };
            match run.await {
                Ok(()) => {
                    paired += 1;
                    eprintln!("{shown} ({}): two ends paired through a topic", service.id());
                }
                // The limit of a server of another party says nothing about this crate.
                Err(why) if limited(&why.to_string()) => eprintln!("skip: {shown} ({}): {why}", service.id()),
                Err(why) => {
                    eprintln!("{shown} ({}): {why}", service.id());
                    failed.push(format!("{} {shown}: {why}", service.id()));
                }
            }
        }
    }
    assert!(failed.is_empty(), "the servers that failed: {failed:?}");
    assert!(paired > 0, "no ntfy server paired two ends");
}

/// Whether an ntfy server refused for its own limit.
fn limited(why: &str) -> bool {
    why.contains("HTTP 429") || why.contains("limits this end")
}
