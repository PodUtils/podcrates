//! Connections that a client opens ahead of its login, with real sockets: the
//! dial at the first data, the places, each refusal, and the stop.

mod common;

use std::time::Duration;

use common::{Served, UPGRADE, ask, ask_ahead, echo, good, settings, soon};
use pod_portal::Settings;
use pod_ws::RelaySession;
use pod_ws::frame::OPCODE_CLOSE;
use tokio::net::{TcpListener, TcpStream};

const LAZY: &str = "/ws?dial=lazy";

/// The code and the reason of the Close that `client` gets.
async fn closed(client: &RelaySession<TcpStream>) -> (Option<u16>, String) {
    let frame = soon("the Close", client.read_frame()).await.unwrap();
    assert_eq!(frame.opcode, OPCODE_CLOSE);
    pod_ws::close::close_code_and_reason(&frame.payload)
}

/// The target gets its connection with the first byte, and not before. The
/// first message comes whole.
#[tokio::test]
async fn the_target_is_dialed_at_the_first_data() {
    pod_testkit::need_loopback!();
    let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let served = Served::new(settings(&[format!("vm={}", target.local_addr().unwrap())])).await;
    let (client, waits) = ask_ahead(served.at, LAZY, &good()).await.unwrap();
    assert!(waits, "the server says that it waits");
    // An empty message is no data.
    client.send_binary(b"").await.unwrap();
    let early = tokio::time::timeout(Duration::from_millis(300), target.accept()).await;
    assert!(early.is_err(), "a dial before the first data");
    let status = served.portal.status();
    assert_eq!((status.open, status.ahead, status.opened_total), (0, 1, 0));
    client.send_binary(b"SSH-2.0-x\r\n").await.unwrap();
    let (mut tcp, _) = soon("the dial", target.accept()).await.unwrap();
    let mut got = [0; 11];
    soon("the first data", tokio::io::AsyncReadExt::read_exact(&mut tcp, &mut got)).await.unwrap();
    assert_eq!(&got, b"SSH-2.0-x\r\n");
    tokio::io::AsyncWriteExt::write_all(&mut tcp, b"SSH-2.0-y").await.unwrap();
    assert_eq!(soon("the answer", client.read_frame()).await.unwrap().payload, b"SSH-2.0-y");
    let status = served.portal.status();
    assert_eq!((status.open, status.ahead, status.opened_total, status.ahead_total), (1, 0, 1, 1));
    let log = served.log();
    assert!(log.contains("portal.ahead ") && log.contains("portal.open ahead=1 "), "{log}");
}

/// Connections that wait take no slot of a login, and have a limit of their
/// own. The checks of the upgrade stay in front of them.
#[tokio::test]
async fn connections_ahead_have_places_of_their_own() {
    pod_testkit::need_loopback!();
    let settings = Settings { max_connections: 1, max_ahead: 2, ..settings(&[format!("vm={}", echo("").await)]) };
    let served = Served::new(settings).await;
    let first = ask_ahead(served.at, LAZY, &good()).await.unwrap().0;
    let second = ask_ahead(served.at, LAZY, &good()).await.unwrap().0;
    let full = ask_ahead(served.at, LAZY, &good()).await.map(drop).expect_err("no place");
    assert_eq!((full.status, full.code(), full.body["limit"].as_u64()), (429, "ahead_full", Some(2)));
    assert!(full.header("retry-after").is_some());
    for (path, fields, code) in
        [(LAZY, UPGRADE.to_string(), "forbidden"), ("/ws/no?dial=lazy", good(), "unknown_target")]
    {
        assert_eq!(ask_ahead(served.at, path, &fields).await.map(drop).expect_err("a refusal").code(), code);
    }
    let login = ask(served.at, "/ws", &good()).await.expect("the slot is free");
    // The slot is taken now: the word of the refusal is in the Close.
    first.send_binary(b"k").await.unwrap();
    assert_eq!(closed(&first).await, (Some(1013), "busy".into()));
    first.send_close(1000, "").await.unwrap();
    drop(login);
    served.until("a free slot", |status| status.open == 0).await;
    second.send_binary(b"k").await.unwrap();
    assert_eq!(soon("the echo", second.read_frame()).await.unwrap().payload, b"k");
    served.until("each place is free", |status| status.ahead == 0).await;
}

/// The owner is checked at the first data and not at the upgrade, and the
/// Close has the word of each fault.
#[tokio::test]
async fn a_target_that_is_not_reached_is_a_close_with_its_word() {
    pod_testkit::need_loopback!();
    let (_held, refused) = pod_testkit::refused::refused();
    let missing = std::env::temp_dir().join(format!("portal-ahead-{}-none", std::process::id()));
    let targets = [format!("gone={refused}"), format!("file=@{}", missing.display())];
    let served = Served::new(settings(&targets)).await;
    for (path, word) in [("/ws/gone?dial=lazy", "refused"), ("/ws/file?dial=lazy", "owner_file_missing")] {
        let (client, waits) = ask_ahead(served.at, path, &good()).await.unwrap();
        assert!(waits);
        client.send_binary(b"k").await.unwrap();
        assert_eq!(closed(&client).await, (Some(1011), word.into()));
        client.send_close(1000, "").await.unwrap();
        served.until("the count", |status| status.refused[word] == 1 && status.open + status.ahead == 0).await;
    }
    assert_eq!(served.portal.status().targets[1].last_error.as_deref(), Some("owner_file_missing"));
}

/// With no place at all, the server dials at once and says nothing.
#[tokio::test]
async fn a_server_with_no_places_dials_at_the_upgrade() {
    pod_testkit::need_loopback!();
    let settings = Settings { max_ahead: 0, ..settings(&[format!("vm={}", echo("hello").await)]) };
    let served = Served::new(settings).await;
    for path in [LAZY, "/ws"] {
        let (client, waits) = ask_ahead(served.at, path, &good()).await.unwrap();
        assert!(!waits);
        assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
    }
}

/// A stop with a long drain ends each connection that waits, and an open one
/// goes on.
#[tokio::test]
async fn a_drain_keeps_sessions_and_ends_connections_ahead() {
    pod_testkit::need_loopback!();
    let settings = Settings { drain: Duration::from_secs(3600), ..settings(&[format!("vm={}", echo("").await)]) };
    let served = Served::new(settings).await;
    let login = ask(served.at, "/ws", &good()).await.unwrap();
    let waits = ask_ahead(served.at, LAZY, &good()).await.unwrap().0;
    let portal = served.portal.clone();
    let stop = tokio::spawn(async move { portal.stop().await });
    assert_eq!(closed(&waits).await, (Some(1001), "the server stops".into()));
    waits.send_close(1000, "").await.unwrap();
    served.until("the place is free", |status| status.ahead == 0).await;
    login.send_binary(b"still here").await.unwrap();
    assert_eq!(soon("the echo", login.read_frame()).await.unwrap().payload, b"still here");
    login.send_close(1000, "").await.unwrap();
    assert!(soon("the stop", stop).await.unwrap());
    assert!(served.log().contains("portal.ahead_close "), "{}", served.log());
}
