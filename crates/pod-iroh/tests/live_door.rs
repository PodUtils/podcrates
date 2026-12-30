//! The far end of the iroh road asks its admission for each session, not for
//! each connection alone, and again for what is open when its door changed.

mod common;

use std::sync::{Arc, Mutex};

use iroh::endpoint::Connection;
use iroh::{Endpoint, EndpointAddr, PublicKey};
use pod_iroh::ALPN;
use pod_session::client::{self, Client};
use pod_session::keep::Keeper;
use pod_session::{Ask, Door, OsEntropy, Settings};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;

use common::{limit, options, proxy, relay};

const PIPE: usize = 64 * 1024;

/// A far end that lets in each key that is not in `removed`, two clients
/// with a connection each, and the far ends of the targets that open.
struct Road {
    removed: Arc<Mutex<Vec<PublicKey>>>,
    door: Arc<Door>,
    clients: [(Endpoint, Connection); 2],
    targets: mpsc::UnboundedReceiver<DuplexStream>,
    relay_url: iroh::RelayUrl,
    _far: Endpoint,
}

/// The road, and its relay, which stops when it goes.
async fn road() -> (Road, impl Sized) {
    let (relay_url, relay) = relay().await;
    let (proxy, _) = proxy(relay_url.port().unwrap()).await;
    let far = pod_iroh::bind(&options(&relay_url, proxy, true)).await.expect("the far end");
    tokio::time::timeout(limit(), far.online()).await.expect("the far end has its home relay");
    let (targets_tx, targets) = mpsc::unbounded_channel();
    let open = move || {
        let (target, far_end) = tokio::io::duplex(PIPE);
        let sent = targets_tx.send(far_end).map_err(|e| e.to_string());
        async move { sent.map(|()| target) }
    };
    let (removed, door): (Arc<Mutex<Vec<PublicKey>>>, _) = (Arc::default(), Door::new());
    let asked = removed.clone();
    let admit = move |key: &PublicKey| !asked.lock().unwrap().contains(key);
    let settings = Settings::default();
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    tokio::spawn(pod_iroh::far::serve_kept(far.clone(), settings, 64 << 20, open, admit, keeper, door.clone()));
    let client = async || {
        let near = pod_iroh::bind(&options(&relay_url, proxy, false)).await.expect("the client");
        let addr = EndpointAddr::new(far.id()).with_relay_url(relay_url.clone());
        let connection = tokio::time::timeout(limit(), near.connect(addr, ALPN)).await.unwrap().expect("a connection");
        (near, connection)
    };
    let clients = [client().await, client().await];
    (Road { removed, door, clients, targets, relay_url, _far: far }, relay)
}

impl Road {
    /// A new session of a client, its layer's handshake done.
    async fn session(&self, client: usize) -> Result<Client<pod_iroh::Stream>, String> {
        let stream = pod_iroh::open_session(&self.clients[client].1).await.map_err(|e| e.to_string())?;
        tokio::time::timeout(limit(), client::start(stream, Ask::New, Settings::default(), &mut OsEntropy))
            .await
            .expect("an answer to the handshake")
            .map_err(|e| format!("{e:?}"))
    }

    /// The owner removes the key of a client: the list alone.
    fn remove(&self, client: usize) {
        self.removed.lock().unwrap().push(self.clients[client].0.id());
    }

    /// The far end closes the connection of a client in the words of a refusal.
    async fn refused(&self, client: usize) {
        let closed = tokio::time::timeout(limit(), self.clients[client].1.closed()).await.expect("the connection ends");
        assert!(closed.to_string().contains(pod_iroh::allow::REFUSED_REASON), "{closed}");
    }

    async fn target(&mut self) -> DuplexStream {
        tokio::time::timeout(limit(), self.targets.recv()).await.unwrap().expect("a target")
    }
}

/// A connection from before the removal opens no session after it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removed_key_opens_no_session_on_a_connection_that_is_open() {
    let (mut road, _relay) = road().await;
    let _first = road.session(0).await.expect("a session of a key that the list holds");
    let _target = road.target().await;
    road.remove(0);
    let second = road.session(0).await;
    assert!(second.is_err(), "a removed key opened a session");
    assert!(road.targets.try_recv().is_err(), "a removed key reached a target");
    road.refused(0).await;
}

/// A stream that the client spoils before its first byte, or with an unknown
/// one, does not end the watch of its connection: it takes more sessions, and
/// a change of the door still closes it. The far end that several roads share
/// has nothing else that would.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_spoiled_stream_ends_no_watch_of_its_connection() {
    let (mut road, _relay) = road().await;
    let _first = road.session(0).await.expect("a session");
    let _target = road.target().await;
    for first in [None, Some(0xEE)] {
        let (mut send, _recv) = road.clients[0].1.open_bi().await.expect("a stream");
        if let Some(byte) = first {
            send.write_all(&[byte]).await.expect("a byte");
            send.finish().expect("the end of the stream");
        } else {
            send.reset(0u32.into()).expect("a reset");
        }
    }
    let _second = road.session(0).await.expect("the connection takes one more session");
    let _other = road.target().await;
    road.remove(0);
    road.door.changed();
    road.refused(0).await;
}

/// The far end of a target reads its end, and no byte.
async fn closes(mut target: DuplexStream) {
    let mut rest = Vec::new();
    tokio::time::timeout(limit(), target.read_to_end(&mut rest)).await.expect("the target closes").unwrap();
    assert!(rest.is_empty());
}

/// The door changed: the sessions of the removed key end, with a link or
/// with none, and the session of the other key goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_of_the_door_ends_the_open_sessions_of_a_removed_key() {
    let (mut road, _relay) = road().await;
    let stays = road.session(1).await.expect("a session of the other key");
    let mut kept = road.target().await;
    for link_lost in [false, true] {
        let gone = road.session(0).await.expect("a session");
        let target = road.target().await;
        if link_lost {
            // The client goes, and its session waits for a resume.
            drop(gone);
            road.clients[0].1.close(0u32.into(), b"the test lost it");
            road.remove(0);
            road.door.changed();
            closes(target).await;
        } else {
            road.remove(0);
            road.door.changed();
            closes(target).await;
            road.refused(0).await;
            // The owner adds the key again, and the client comes again.
            road.removed.lock().unwrap().clear();
            let addr = EndpointAddr::new(road._far.id()).with_relay_url(road.relay_url.clone());
            let again = tokio::time::timeout(limit(), road.clients[0].0.connect(addr, ALPN)).await.unwrap();
            road.clients[0].1 = again.expect("a connection again");
        }
    }
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let carried = tokio::spawn(stays.run(app_end));
    let both = async {
        app.write_all(b"up").await.unwrap();
        let mut got = [0u8; 2];
        kept.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"up");
    };
    tokio::time::timeout(limit(), both).await.expect("the other session goes on");
    carried.abort();
}
