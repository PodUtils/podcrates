//! The door of a node on the road of this crate (`ends::Node::door`): a
//! change ends the open session of a removed key that [`E2e`] or [`Routed`]
//! serves, closes its target, and leaves nothing that a resume of the layer
//! carries on.

#![cfg(feature = "pair")]

mod e2e_harness;
mod support;

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use e2e_harness::{LIMIT, PIPE, identity, node};
use pod_e2e::Error;
use pod_e2e::ends::{self, Node};
use pod_identity::PublicKey;
use pod_relay::reverse::routes::{Grant, Route, Routed, Routes};
use pod_relay::reverse::{E2e, Handler, Layered, Opening, SessionId as RelayId};
use pod_session::client::{self, Outcome};
use pod_session::resume::{self, Next};
use pod_session::{Ask, End, Ended, OsEntropy, Settings};
use pod_testkit::host::scaled;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

type Lines = Arc<Mutex<Vec<String>>>;

/// A node that lets the key 1 in until the switch says that it is removed.
fn listed() -> (Node, Arc<AtomicBool>, Lines) {
    let removed = Arc::new(AtomicBool::new(false));
    let asked = removed.clone();
    let (node, lines) = node(identity(2), move |_| match asked.load(Ordering::SeqCst) {
        true => Err("the owner removed it".into()),
        false => Ok(()),
    });
    (node, removed, lines)
}

/// A handler whose targets are pipes; their far ends go to the test.
struct Pipes(mpsc::UnboundedSender<DuplexStream>);

impl Handler for Pipes {
    type Stream = DuplexStream;

    fn open(&self, _id: RelayId) -> Opening<DuplexStream> {
        let (ours, far) = tokio::io::duplex(PIPE);
        let _ = self.0.send(far);
        Box::pin(std::future::ready(Ok(ours)))
    }
}

fn relay_id(n: u8) -> RelayId {
    RelayId::parse(format!("{n:032x}").as_bytes()).unwrap()
}

async fn in_time<F: Future>(what: &str, wait: F) -> F::Output {
    tokio::time::timeout(scaled(LIMIT), wait).await.unwrap_or_else(|_| panic!("{what} did not come in time"))
}

/// One byte each way between the operator's application and the target.
async fn one_byte(app: &mut DuplexStream, target: &mut (impl AsyncRead + AsyncWrite + Unpin)) {
    let turn = async {
        app.write_u8(1).await.unwrap();
        assert_eq!(target.read_u8().await.unwrap(), 1);
        target.write_u8(2).await.unwrap();
        assert_eq!(app.read_u8().await.unwrap(), 2);
    };
    in_time("a byte each way", turn).await;
}

/// The operator of the key 1 over `pipe`, the node's side of a session.
fn operator_over(mut pipe: DuplexStream, route: Option<&str>) -> (DuplexStream, JoinHandle<Result<PublicKey, Error>>) {
    let (app, app_end) = tokio::io::duplex(PIPE);
    let (mut cipher, session) = ends::operator_to(app_end, identity(1), |_| Ok(()), route.map(String::from));
    tokio::spawn(async move {
        let _ = tokio::io::copy_bidirectional(&mut cipher, &mut pipe).await;
    });
    (app, tokio::spawn(session))
}

/// The owner removes the key: the target closes, the operator's side ends,
/// and the node says one line.
async fn removed_ends(
    (node, removed, lines): (Node, Arc<AtomicBool>, Lines),
    mut target: impl AsyncRead + Unpin,
    operator: JoinHandle<Result<PublicKey, Error>>,
) {
    removed.store(true, Ordering::SeqCst);
    node.door.changed();
    let mut rest = Vec::new();
    in_time("the end of the target", target.read_to_end(&mut rest)).await.unwrap();
    assert!(rest.is_empty());
    let ended = in_time("the end of the operator", operator).await.unwrap();
    assert!(matches!(ended, Err(Error::Cut)), "{ended:?}");
    let lines = lines.lock().unwrap().clone();
    assert_eq!(lines.iter().filter(|line| line.contains("the owner removed it")).count(), 1, "{lines:?}");
}

#[tokio::test]
async fn a_removed_key_ends_its_session_of_the_handler_of_the_channel() {
    for admitted in [false, true] {
        let door = listed();
        let (targets, mut opened) = mpsc::unbounded_channel();
        let handler = E2e::new(Pipes(targets), door.0.clone());
        let pipe = match admitted {
            true => handler.open_admitted(relay_id(1), Box::new(|| true)).await,
            false => handler.open(relay_id(1)).await,
        };
        let (mut app, operator) = operator_over(pipe.unwrap(), None);
        let mut target = in_time("the target", opened.recv()).await.unwrap();
        one_byte(&mut app, &mut target).await;
        removed_ends(door, target, operator).await;
    }
}

#[tokio::test]
async fn a_removed_key_ends_its_session_of_a_route() {
    pod_testkit::need_loopback!();
    for admitted in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let grant: Arc<Grant> = Arc::new(|_: &PublicKey, _: &str| Ok(()));
        let routes = Routes {
            routes: Arc::new(vec![Route { name: Some("web".into()), host: "127.0.0.1".into(), port }]),
            grant,
            timeout: LIMIT,
            sshd: false,
            exit: None,
            shared: None,
            dialer: support::dialer(),
        };
        let door = listed();
        let handler = Routed::new(routes, door.0.clone());
        let pipe = match admitted {
            true => handler.open_admitted(relay_id(1), Box::new(|| true)).await,
            false => handler.open(relay_id(1)).await,
        };
        let (mut app, operator) = operator_over(pipe.unwrap(), Some("web"));
        let (mut target, _) = in_time("the dial of the route", listener.accept()).await.unwrap();
        one_byte(&mut app, &mut target).await;
        removed_ends(door, target, operator).await;
    }
}

/// A member that signs a bearer for its own key, or for another one: the
/// session ends when the owner removes the member, and a new bearer of it
/// opens no session.
#[cfg(feature = "grant")]
#[tokio::test]
async fn a_bearer_of_a_removed_member_keeps_no_session() {
    use pod_e2e::Binding;
    use pod_relay::grant::{Bearers, bearer};
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    for holder in [1, 3] {
        let (mut node, removed, lines) = listed();
        let (bearers, gone, member) = (Bearers::default(), removed.clone(), identity(1).public());
        node.redeem = Some(Arc::new(move |peer: &PublicKey, _: &pod_e2e::Ask, blob: &[u8]| {
            // The issuers of a node: the members that its list holds now.
            let signers = |key: &PublicKey| *key == member && !gone.load(Ordering::SeqCst);
            let verified = bearers.verify(blob, ends::binding().as_ref(), peer, signers, now());
            ends::Redemption::bearer(verified.map_err(|refused| refused.to_string()))
        }));
        let (targets, mut opened) = mpsc::unbounded_channel();
        let handler = E2e::new(Pipes(targets), node.clone());
        let session = |n: u8| {
            let pipe = handler.open(relay_id(n));
            async move {
                let (app, app_end) = tokio::io::duplex(PIPE);
                let mint = move |_: PublicKey, binding: Binding| {
                    let blob = bearer::mint(&identity(1), identity(holder).public(), &binding, now(), [n; 32]);
                    std::future::ready(Some(blob))
                };
                let (mut cipher, session) =
                    ends::operator_bound(app_end, identity(holder), |_| Ok(()), None, mint, None, |_| {});
                let mut pipe = pipe.await.unwrap();
                tokio::spawn(async move {
                    let _ = tokio::io::copy_bidirectional(&mut cipher, &mut pipe).await;
                });
                (app, tokio::spawn(session))
            }
        };
        let (mut app, operator) = session(1).await;
        let mut target = in_time("the target", opened.recv()).await.unwrap();
        one_byte(&mut app, &mut target).await;
        removed_ends((node.clone(), removed, lines), target, operator).await;
        let (_app, operator) = session(2).await;
        let ended = in_time("the end of the new session", operator).await.unwrap();
        assert!(matches!(ended, Err(Error::Refused(_))), "{ended:?}");
        assert!(opened.try_recv().is_err(), "a bearer of a removed member opened a target");
    }
}

/// A link of the layer to `handler`, until the test cuts it.
async fn link<H: Handler<Stream = DuplexStream>>(handler: &H, n: u8) -> (DuplexStream, oneshot::Sender<()>) {
    let mut node_side = handler.open(relay_id(n)).await.unwrap();
    let (client, mut relay_side) = tokio::io::duplex(PIPE);
    let (cut, cuts) = oneshot::channel();
    tokio::spawn(async move {
        tokio::select! {
            _ = cuts => {}
            _ = tokio::io::copy_bidirectional(&mut relay_side, &mut node_side) => {}
        }
    });
    (client, cut)
}

/// The key goes while a link carries the session, or while the session waits
/// for its client's resume: the resume finds the end of the session alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removed_key_leaves_nothing_for_a_resume_of_the_layer() {
    for link_lost in [false, true] {
        let door = listed();
        let (targets, mut opened) = mpsc::unbounded_channel();
        let settings = Settings { resume_deadline: Duration::from_secs(60), ..Settings::default() };
        let handler = Arc::new(Layered::new(E2e::new(Pipes(targets), door.0.clone()), settings, 64 << 20));
        let (first, cut) = link(handler.as_ref(), 1).await;
        let client = in_time("the layer", client::start(first, Ask::New, settings, &mut OsEntropy)).await.unwrap();
        // A resume waits until the test lets it go.
        let (resumes, resumed) = oneshot::channel::<()>();
        let mut resumed = Some(resumed);
        let connect = move |_: &Ended| {
            let (handler, resumed) = (handler.clone(), resumed.take());
            async move {
                match resumed {
                    Some(resumed) => {
                        let _ = resumed.await;
                        let (again, cut) = link(handler.as_ref(), 2).await;
                        // The second link lives as long as its ends.
                        std::mem::forget(cut);
                        Next::Link(again)
                    }
                    None => Next::Stop("a third link".into()),
                }
            }
        };
        let (mut app, app_end) = tokio::io::duplex(PIPE);
        let (cipher, session) = ends::operator(app_end, identity(1), |_| Ok(()));
        let operator = tokio::spawn(session);
        let layer = tokio::spawn(async move { resume::run(client, cipher, connect, |_| {}, &mut OsEntropy).await });
        let mut target = in_time("the target", opened.recv()).await.unwrap();
        one_byte(&mut app, &mut target).await;
        let mut kept = Some(cut);
        if link_lost {
            let _ = kept.take().map(|cut| cut.send(()));
            door.1.store(true, Ordering::SeqCst);
            door.0.door.changed();
            let mut rest = Vec::new();
            in_time("the end of the target", target.read_to_end(&mut rest)).await.unwrap();
            let _ = resumes.send(());
            let ended = in_time("the end of the operator", operator).await.unwrap();
            assert!(matches!(ended, Err(Error::Cut)), "{ended:?}");
        } else {
            removed_ends(door, target, operator).await;
        }
        let outcome = in_time("the end of the layer", layer).await.unwrap();
        assert!(
            matches!(&outcome, Outcome::Layer(ended) if matches!(ended.end, End::Closed(_) | End::LocalEnd)),
            "link lost: {link_lost}: {outcome:?}"
        );
        assert!(opened.try_recv().is_err(), "a resume opened a target again");
    }
}
