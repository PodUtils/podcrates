//! The door of a session that a handover moves: the next binary asks its own
//! admission as it takes the session, and at each change after. The layer is
//! a copy between two pipes that the test stops while no byte is on its way;
//! the target is a TCP connection on the loopback, which a handover moves.

mod e2e_harness;
mod live_list;

use e2e_harness::{PIPE, identity};
use live_list::{List, REMOVED, in_time, passes, signed_as, signed_by, takes};
use pod_e2e::ends::{self, Credential, EVENT_ENDED, Node, Vouch};
use pod_e2e::hold::{self, ChannelState, Stay, state::NO_STAY};
use pod_e2e::legs::{Frames, Leases, WINDOW};
use pod_e2e::{Ask, Error};
use pod_identity::PublicKey;
use pod_session::SessionId;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, DuplexStream};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

const ID: SessionId = SessionId([7; 16]);

/// The layer's part: a copy between the operator's stream and the node's
/// pipe, which gives both back when the test stops it.
struct Layer {
    stop: oneshot::Sender<()>,
    copy: JoinHandle<(DuplexStream, DuplexStream)>,
}

impl Layer {
    fn between(mut cipher: DuplexStream, mut pipe: DuplexStream) -> Layer {
        let (stop, mut stopped) = oneshot::channel();
        let copy = tokio::spawn(async move {
            tokio::select! {
                _ = &mut stopped => {}
                _ = tokio::io::copy_bidirectional(&mut cipher, &mut pipe) => {}
            }
            (cipher, pipe)
        });
        Layer { stop, copy }
    }

    async fn stop(self) -> (DuplexStream, DuplexStream) {
        let _ = self.stop.send(());
        in_time("the stop of the layer", self.copy).await.unwrap()
    }
}

/// A session of the key 1 to the route `web`, with bytes carried both ways.
struct Open {
    app: DuplexStream,
    operator: JoinHandle<Result<PublicKey, Error>>,
    target: TcpStream,
    layer: Layer,
}

async fn open(node: &Node, grant: Option<Vec<u8>>) -> Open {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let (cipher, session) = ends::operator_granted(app_end, identity(1), |_| Ok(()), Some("web".into()), grant);
    let operator = tokio::spawn(session);
    let (pipe, theirs) = tokio::io::duplex(PIPE);
    let serving = node.clone();
    let served = async move {
        let dial = |_, _| async move { Ok(TcpStream::connect(at).await.unwrap()) };
        ends::serve_routed(theirs, &serving, dial).await;
    };
    // As the layer opens a session: the task takes its hold by the id.
    pod_session::handover::scope(ID, async { drop(tokio::spawn(node.holds.holding(served))) }).await;
    let layer = Layer::between(cipher, pipe);
    let (mut target, _) = in_time("the dial of the target", listener.accept()).await.unwrap();
    passes(&mut app, &mut target).await;
    Open { app, operator, target, layer }
}

/// A session between two binaries: what the first one gave.
struct Moved {
    app: DuplexStream,
    operator: JoinHandle<Result<PublicKey, Error>>,
    target: TcpStream,
    cipher: DuplexStream,
    socket: TcpStream,
    channel: Vec<u8>,
}

async fn moved(node: &Node, grant: Option<Vec<u8>>) -> Moved {
    let Open { app, operator, target, layer } = open(node, grant).await;
    let (cipher, pipe) = layer.stop().await;
    let moved = in_time("the move", node.holds.move_out(pipe, ID)).await.unwrap();
    moved.socket.set_nonblocking(true).unwrap();
    let socket = TcpStream::from_std(moved.socket).unwrap();
    let channel = moved.channel.expect("the state of the channel").to_vec();
    Moved { app, operator, target, cipher, socket, channel }
}

/// The far end of the target reads its end, and no byte.
async fn closes(target: &mut TcpStream) {
    let mut rest = Vec::new();
    in_time("the end of the target", target.read_to_end(&mut rest)).await.unwrap();
    assert!(rest.is_empty());
}

#[tokio::test]
async fn a_session_after_a_handover_is_asked_again_and_ends_with_its_key() {
    pod_testkit::need_loopback!();
    let (_, before, _) = List::node();
    let Moved { mut app, operator, mut target, cipher, socket, channel } = moved(&before, None).await;
    let (list, next, said) = List::node();
    let pipe = hold::resume(ID, &channel, socket, &next).unwrap();
    let web = (identity(1).public(), Ask::Route("web".into()));
    assert_eq!(list.asked(), std::slice::from_ref(&web), "asked as it came, for what it asked first");
    let _layer = Layer::between(cipher, pipe);
    passes(&mut app, &mut target).await;
    list.remove(identity(1).public());
    next.door.changed();
    closes(&mut target).await;
    let ended = in_time("the end of the operator", operator).await.unwrap();
    assert!(matches!(ended, Err(Error::Cut)), "{ended:?}");
    assert_eq!(list.asked(), [web.clone(), web]);
    let ended = said.of(EVENT_ENDED);
    assert!(ended.len() == 1 && ended[0].contains(REMOVED), "{ended:?}");
}

/// The change came between the last question of the first binary and the
/// next one: the session ends as it comes, and nothing starts.
#[tokio::test]
async fn a_key_removed_during_the_handover_ends_as_the_next_binary_takes_it() {
    pod_testkit::need_loopback!();
    let (_, before, _) = List::node();
    let mut moved = moved(&before, None).await;
    let (list, next, said) = List::node();
    list.remove(identity(1).public());
    let why = hold::resume(ID, &moved.channel, moved.socket, &next).expect_err("a removed key went on");
    assert!(!why.contains(REMOVED), "the operator can hear these words: {why}");
    closes(&mut moved.target).await;
    assert!(next.holds.is_empty(), "a hold of a session that ended");
    let ended = said.of(EVENT_ENDED);
    assert!(ended.len() == 1 && ended[0].contains(REMOVED), "{ended:?}");
}

/// The state carries the keys of a credential, and the next binary's own
/// function answers for them.
#[tokio::test]
async fn the_next_binary_answers_for_the_holder_of_a_credential() {
    pod_testkit::need_loopback!();
    let (_, mut before, _) = List::node();
    before.redeem = Some(takes(Credential::Grant));
    let mut moved = moved(&before, Some(signed_by(2))).await;
    let (list, mut next, _) = List::node();
    let asked: Arc<Mutex<Vec<Vouch>>> = Arc::default();
    let kept = asked.clone();
    next.vouched = Some(Arc::new(move |vouch: &Vouch| {
        kept.lock().unwrap().push(vouch.clone());
        Err("the holder was removed".into())
    }));
    assert!(hold::resume(ID, &moved.channel, moved.socket, &next).is_err());
    closes(&mut moved.target).await;
    let (issuer, holder) = (identity(2).public(), identity(1).public());
    assert_eq!(*asked.lock().unwrap(), [Vouch { issuer, serial: None, holder, ask: Ask::Route("web".into()) }]);
    assert_eq!(list.asked(), []);
}

/// The state carries the serial of a credential: one that was revoked during
/// the handover ends its session as it comes, and one that is revoked later
/// ends it at the change.
#[tokio::test]
async fn a_revoked_serial_ends_its_session_after_a_handover() {
    pod_testkit::need_loopback!();
    for revoked_between in [true, false] {
        let (_, mut before, _) = List::node();
        before.redeem = Some(takes(Credential::Grant));
        let mut moved = moved(&before, Some(signed_as(2, 7))).await;
        let (_, mut next, said) = List::node();
        let revoked = Arc::new(Mutex::new(revoked_between));
        let list = revoked.clone();
        next.vouched = Some(Arc::new(move |vouch: &Vouch| match vouch.serial {
            Some(7) if *list.lock().unwrap() => Err("the owner revoked it".into()),
            Some(7) => Ok(()),
            other => Err(format!("another serial: {other:?}")),
        }));
        let resumed = hold::resume(ID, &moved.channel, moved.socket, &next);
        if revoked_between {
            assert!(resumed.is_err(), "the session of a revoked serial");
        } else {
            let _layer = Layer::between(moved.cipher, resumed.unwrap());
            passes(&mut moved.app, &mut moved.target).await;
            *revoked.lock().unwrap() = true;
            next.door.changed();
        }
        closes(&mut moved.target).await;
        let ended = said.of(EVENT_ENDED);
        assert!(ended.len() == 1 && ended[0].contains("the owner revoked it"), "{ended:?}");
    }
}

/// The state says that a credential of the node's own key let the session
/// in, so by default the door of the next binary does not end it.
#[tokio::test]
async fn a_session_by_a_grant_of_the_node_goes_on_after_a_handover() {
    pod_testkit::need_loopback!();
    let (_, mut before, _) = List::node();
    before.redeem = Some(takes(Credential::Grant));
    let Moved { mut app, mut target, cipher, socket, channel, .. } = moved(&before, Some(signed_by(2))).await;
    let (list, next, _) = List::node();
    list.remove(identity(1).public());
    let pipe = hold::resume(ID, &channel, socket, &next).unwrap();
    let _layer = Layer::between(cipher, pipe);
    next.door.changed();
    passes(&mut app, &mut target).await;
    assert_eq!(list.asked(), []);
}

/// The state carries the issuer of a credential: the next binary asks for
/// the issuer as it takes the session, and at each change after.
#[tokio::test]
async fn a_session_by_a_credential_ends_with_its_issuer_after_a_handover() {
    pod_testkit::need_loopback!();
    let issuer = (identity(3).public(), Ask::Route("web".into()));
    for removed_between in [true, false] {
        let (_, mut before, _) = List::node();
        before.redeem = Some(takes(Credential::Bearer));
        let mut moved = moved(&before, Some(signed_by(3))).await;
        let (list, next, said) = List::node();
        if removed_between {
            list.remove(issuer.0);
            assert!(hold::resume(ID, &moved.channel, moved.socket, &next).is_err(), "a removed issuer's session");
        } else {
            let pipe = hold::resume(ID, &moved.channel, moved.socket, &next).unwrap();
            let _layer = Layer::between(moved.cipher, pipe);
            passes(&mut moved.app, &mut moved.target).await;
            list.remove(issuer.0);
            next.door.changed();
        }
        closes(&mut moved.target).await;
        assert!(list.asked().iter().all(|asked| *asked == issuer), "{:?}", list.asked());
        let ended = said.of(EVENT_ENDED);
        let named = ended.iter().all(|line| line.contains(&format!("its credential of the issuer {}", issuer.0)));
        assert!(ended.len() == 1 && named, "{ended:?}");
    }
}

/// A state of version 1 does not say what let its session in. No question
/// fits it: the session goes on over this handover and the next one, with
/// nothing asked, and the first change ends it, whatever the list says.
#[tokio::test]
async fn a_session_of_a_state_of_version_1_goes_on_until_the_door_changes() {
    pod_testkit::need_loopback!();
    let (_, before, _) = List::node();
    let Moved { mut app, mut target, cipher, socket, channel, .. } = moved(&before, None).await;
    let state = ChannelState { stay: Stay::UntilChange, ..ChannelState::decode(&channel).unwrap() };
    // Version 1 ends before the byte of the stay.
    let mut old = state.encode().to_vec();
    old[0] = NO_STAY;
    old.pop();
    let (_, second, _) = List::node();
    let pipe = hold::resume(ID, &old, socket, &second).unwrap();
    let layer = Layer::between(cipher, pipe);
    passes(&mut app, &mut target).await;
    let (cipher, pipe) = layer.stop().await;
    let moved = in_time("the second move", second.holds.move_out(pipe, ID)).await.unwrap();
    let socket = TcpStream::from_std(moved.socket).unwrap();
    let (list, third, said) = List::node();
    let pipe = hold::resume(ID, &moved.channel.unwrap(), socket, &third).unwrap();
    let _layer = Layer::between(cipher, pipe);
    passes(&mut app, &mut target).await;
    third.door.changed();
    closes(&mut target).await;
    assert_eq!(list.asked(), []);
    assert_eq!(said.of(EVENT_ENDED).len(), 1);
}

/// How many tokens of one leg `leases` withdraws on a new socket of its role.
fn withdrawn(leases: &Leases) -> usize {
    let count = Arc::new(Mutex::new(0));
    let counted = count.clone();
    let frames: Frames = Arc::new(move |text: String| {
        *counted.lock().unwrap() += usize::from(text.contains(r#""expires":0"#));
    });
    leases.attach(Some(frames));
    *count.lock().unwrap()
}

/// The tokens of one leg of a session that does not go on leave the role:
/// one that the door refuses as it comes, and one whose target cannot move.
#[tokio::test]
async fn a_session_that_a_handover_ends_withdraws_its_tokens() {
    pod_testkit::need_loopback!();
    let (_, before, _) = List::node();
    let moved = moved(&before, None).await;
    let state = ChannelState { lease: Some(([4; 32], 3)), ..ChannelState::decode(&moved.channel).unwrap() };
    let (list, next, _) = List::node();
    list.remove(identity(1).public());
    assert!(hold::resume(ID, &state.encode(), moved.socket, &next).is_err());
    assert_eq!(withdrawn(&next.leases), WINDOW as usize, "of a refused session");

    // A pipe has no socket that can move.
    let (_, node, _) = List::node();
    let (target, mut far) = tokio::io::duplex(PIPE);
    let _lease = withdrawn(&node.leases);
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let (cipher, session) = ends::operator(app_end, identity(1), |_| Ok(()));
    let _operator = tokio::spawn(session);
    let (pipe, theirs) = tokio::io::duplex(PIPE);
    let serving = node.clone();
    let served = async move { ends::serve_node(theirs, &serving, || std::future::ready(Ok(target))).await };
    pod_session::handover::scope(ID, async { drop(tokio::spawn(node.holds.holding(served))) }).await;
    let layer = Layer::between(cipher, pipe);
    passes(&mut app, &mut far).await;
    assert_eq!(node.leases.held(), 1);
    node.leases.attach(None);
    let (_cipher, pipe) = layer.stop().await;
    assert!(in_time("the move", node.holds.move_out(pipe, ID)).await.is_err(), "a pipe moved");
    assert_eq!(withdrawn(&node.leases), WINDOW as usize, "of a session whose target did not move");
}

/// A handover and a no at the same moment, in each order: one thread, so the
/// session's task runs only once both came. The session ends here, and the
/// handover hears so at once, not at the limit of its wait.
#[tokio::test]
async fn a_handover_and_a_no_at_the_same_moment_end_the_session() {
    pod_testkit::need_loopback!();
    for handover_first in [false, true] {
        let (list, node, said) = List::node();
        let Open { app: _app, operator: _operator, mut target, layer } = open(&node, None).await;
        let (_cipher, pipe) = layer.stop().await;
        let mut moving = node.holds.move_out(pipe, ID);
        if handover_first {
            tokio::select! {
                biased;
                _ = &mut moving => panic!("the session moved before its task ran"),
                () = std::future::ready(()) => {}
            }
        }
        list.remove(identity(1).public());
        node.door.changed();
        let why = in_time("the answer to the handover", moving).await.err().expect("a removed key moved");
        assert!(why.contains("ended before it could move"), "{why}");
        closes(&mut target).await;
        assert_eq!(said.of(EVENT_ENDED).len(), 1, "handover first: {handover_first}");
        assert!(node.holds.is_empty());
    }
}
