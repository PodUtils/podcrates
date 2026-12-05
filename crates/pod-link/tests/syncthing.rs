//! The syncthing carrier against its stand-in relay on the loopback: a byte
//! stream of 1 MiB in each direction, a link over it, the pin of the device
//! ID of the relay, the token of a private relay, and the refusals of an
//! unknown device and of an unknown key (PodUtils/podnet#819, ask 2).

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::loopback::Loopback;
use pod_identity::{Identity, KeyName};
use pod_link::syncthing::standin::Standin;
use pod_link::syncthing::wire::{self, Message};
use pod_link::syncthing::{DeviceId, Invitation, Syncthing};
use pod_link::{Carrier, CarrierErrorKind, Link, Role, Settings};
use rustls::crypto::CryptoProvider;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

fn ring() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// A made-up identity: the seed is `n` in each byte.
fn id(n: u8) -> Arc<Identity> {
    Arc::new(Identity::from_seed(&[n; 32]))
}

fn carrier(n: u8) -> Syncthing {
    Syncthing::new(Arc::new(Loopback), ring(), id(n))
}

/// A stand-in that takes the devices of the seeds 1 and 2.
async fn standin(token: &str) -> Standin {
    let keys = [1u8, 2].map(|n| KeyName::Key(id(n).public()));
    Standin::start(ring(), keys, token).await.unwrap()
}

fn bytes(len: usize, mul: usize, add: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * mul + add) & 0xff) as u8).collect()
}

#[tokio::test]
async fn one_mib_each_way_through_the_standin() {
    pod_testkit::need_loopback!();
    let relay = standin("").await;
    let (near, far) = (carrier(1), carrier(2));
    let mut listener = far.listen(&relay.address()).await.unwrap();
    let dial = format!("{}&to={}", relay.address(), far.device());
    let (a, b) = tokio::join!(near.dial(&dial), listener.accept());
    let (a, b) = (a.unwrap(), b.unwrap());
    let (up, down) = (bytes(1 << 20, 31, 0), bytes(1 << 20, 17, 5));
    let exchange = |io: pod_link::BoxIo, send: Vec<u8>| async move {
        let (mut r, mut w) = tokio::io::split(io);
        let sent = async move {
            w.write_all(&send).await.unwrap();
            w.shutdown().await.unwrap();
        };
        let mut got = Vec::new();
        let (_, n) = tokio::join!(sent, r.read_to_end(&mut got));
        n.unwrap();
        got
    };
    let both = async { tokio::join!(exchange(a, up.clone()), exchange(b, down.clone())) };
    let (got_a, got_b) = timeout(Duration::from_secs(60), both).await.expect("the transfer in time");
    assert!(got_a == down, "the dialer got {} bytes", got_a.len());
    assert!(got_b == up, "the listener got {} bytes", got_b.len());
}

#[tokio::test]
async fn a_link_runs_over_the_syncthing_carrier() {
    pod_testkit::need_loopback!();
    let relay = standin("secret").await;
    let (near, far) = (carrier(1), carrier(2));
    let mut listener = far.listen(&format!("{}&token=secret", relay.address())).await.unwrap();
    let dial = format!("{}&to={}", relay.address(), far.device());
    let (a, b) = tokio::join!(near.dial(&dial), listener.accept());
    let dialer = Link::new(a.unwrap(), Role::Dialer, Settings::default()).unwrap();
    let acceptor = Link::new(b.unwrap(), Role::Listener, Settings::default()).unwrap();
    let mut out = dialer.open().unwrap();
    let payload = bytes(300_000, 13, 1);
    // The window of a stream holds less than the payload: write and read
    // at the same time.
    let sent = payload.clone();
    let writer = tokio::spawn(async move {
        out.write_all(&sent).await.unwrap();
        out.shutdown().await.unwrap();
    });
    let mut inn = timeout(Duration::from_secs(10), acceptor.accept()).await.unwrap().unwrap();
    let mut got = Vec::new();
    timeout(Duration::from_secs(30), inn.read_to_end(&mut got)).await.unwrap().unwrap();
    writer.await.unwrap();
    assert!(got == payload, "the stream got {} bytes of {}", got.len(), payload.len());
}

#[tokio::test]
async fn a_relay_of_another_device_id_is_refused() {
    pod_testkit::need_loopback!();
    let relay = standin("").await;
    let other = DeviceId([7; 32]);
    let address = format!("relay://{}/?id={other}&to={}", relay.addr(), carrier(2).device());
    let e = carrier(1).dial(&address).await.map(drop).unwrap_err();
    assert_eq!(e.kind, CarrierErrorKind::Refused, "{e}");
    let chain = format!("{e} {:?}", std::error::Error::source(&e));
    assert!(chain.contains(&other.to_string()), "the error names the pinned device: {chain}");
}

#[tokio::test]
async fn a_wrong_token_and_an_unknown_device_are_refused() {
    pod_testkit::need_loopback!();
    let relay = standin("secret").await;
    let e = carrier(2).listen(&relay.address()).await.map(drop).unwrap_err();
    assert!(e.to_string().contains("(3): wrong token"), "{e}");
    let address = format!("{}&to={}", relay.address(), carrier(2).device());
    let e = carrier(1).dial(&address).await.map(drop).unwrap_err();
    assert_eq!(e.kind, CarrierErrorKind::NotFound, "no device waits: {e}");
}

#[tokio::test]
async fn a_session_of_an_unknown_key_is_refused() {
    pod_testkit::need_loopback!();
    let relay = standin("").await;
    let endpoint = pod_link::syncthing::Endpoint::parse(&relay.address()).unwrap();
    let near = carrier(1);
    let client = near.client(&endpoint).unwrap();
    let invitation = Invitation {
        from: None,
        key: vec![1; 32],
        host: relay.addr().ip().to_string(),
        port: relay.addr().port(),
        server_socket: false,
    };
    let e = client.join(&invitation).await.map(drop).unwrap_err();
    assert_eq!(e.kind, CarrierErrorKind::NotFound, "{e}");
    // A raw session connection with a message that is not a join.
    let mut raw = TcpStream::connect(relay.addr()).await.unwrap();
    wire::write(&mut raw, &Message::Ping).await.unwrap();
    let answer = wire::read(&mut raw).await.unwrap();
    assert!(matches!(answer, Message::Response { code: 100, .. }), "{answer:?}");
}
