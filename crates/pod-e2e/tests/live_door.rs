//! A node's door that changes while sessions are open (`ends::Door`): the
//! admission is asked again for each open session, with the operator's key
//! or with the issuer of its credential. A no ends the session and closes
//! its target; a yes, and a credential of the node's own key, let it go on.
//! Each test waits for an event of the session: the end of its target, of
//! its task, or its bytes.

mod e2e_harness;
mod live_list;

use std::future::ready;
use std::sync::{Arc, Mutex};

use e2e_harness::{PIPE, identity};
use live_list::{List, in_time, passes, signed_as, signed_by, takes};
use pod_e2e::ends::{self, Credential, EVENT_ENDED, EVENT_IN, EVENT_REFUSED, GRANT_REFUSED, Node, Vouch};
use pod_e2e::person::{Answer, Asker, Gate, Question};
use pod_e2e::{Ask, Error, Refusal};
use pod_identity::PublicKey;
use tokio::io::{AsyncReadExt, DuplexStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// One session: the operator's application and its task, the far end of the
/// node's target, and the node's task.
struct Open {
    app: DuplexStream,
    operator: JoinHandle<Result<PublicKey, Error>>,
    target: DuplexStream,
    served: JoinHandle<()>,
}

/// A session of the key of `seed` at `node`, with bytes carried both ways.
async fn open(node: &Node, seed: u8, grant: Option<Vec<u8>>) -> Open {
    let (ours, mut target) = tokio::io::duplex(PIPE);
    let (mut app, app_end) = tokio::io::duplex(PIPE);

    let (cipher, session) = ends::operator_granted(app_end, identity(seed), |_| Ok(()), None, grant);
    let operator = tokio::spawn(session);
    let node = node.clone();
    let served = tokio::spawn(async move { ends::serve_node(cipher, &node, || ready(Ok::<_, String>(ours))).await });
    passes(&mut app, &mut target).await;
    Open { app, operator, target, served }
}

/// The session ends: its target closes, the node's task ends, and the
/// operator learns that its channel was cut.
async fn ends_whole(mut open: Open) {
    let mut rest = Vec::new();
    in_time("the end of the target", open.target.read_to_end(&mut rest)).await.unwrap();
    assert!(rest.is_empty(), "bytes of nobody at the target");
    in_time("the end of the node's task", open.served).await.unwrap();
    let ended = in_time("the end of the operator", open.operator).await.unwrap();
    assert!(matches!(ended, Err(Error::Cut)), "{ended:?}");
}

#[tokio::test]
async fn a_removed_key_ends_its_open_session_and_its_target_closes() {
    let (list, node, said) = List::node();
    let session = open(&node, 1, None).await;
    list.remove(identity(1).public());
    node.door.changed();
    ends_whole(session).await;
    let ended = said.of(EVENT_ENDED);
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert!(ended[0].contains(&identity(1).public().to_string()), "the key: {ended:?}");
    assert!(ended[0].contains(live_list::REMOVED), "the reason: {ended:?}");
}

/// Two roads of a process, each with a node of its own from `Node::new`, and one
/// door: a change of the list ends the session on each road.
#[tokio::test]
async fn the_nodes_of_one_door_hear_one_change() {
    let (list, first, said) = List::node();
    let second = Node::new(identity(2), first.admit.clone(), first.door.clone(), first.events.clone());
    let sessions = [open(&first, 1, None).await, open(&second, 1, None).await];
    list.remove(identity(1).public());
    assert_eq!(first.door.changed(), 2);
    for session in sessions {
        ends_whole(session).await;
    }
    assert_eq!(said.of(EVENT_ENDED).len(), 2);
}

/// Both sessions ask again at one change, and one alone ends. The session
/// that stays asked before it carried the bytes that came after the change.
#[tokio::test]
async fn the_session_of_another_key_goes_on() {
    let (list, node, said) = List::node();
    let (gone, mut stays) = (open(&node, 1, None).await, open(&node, 3, None).await);
    list.remove(identity(1).public());
    // Each clone of the node says it for all.
    node.clone().door.changed();
    ends_whole(gone).await;
    passes(&mut stays.app, &mut stays.target).await;
    assert_eq!(list.times(&identity(3).public()), 2, "as it opened, and at the change");
    assert_eq!(said.of(EVENT_ENDED).len(), 1);
    // It is asked at each change, not at the first alone.
    list.remove(identity(3).public());
    node.door.changed();
    ends_whole(stays).await;
}

/// A credential of the node's own key is no word of the list: its session
/// goes on beside a session of the door that the same change ends.
#[tokio::test]
async fn a_session_by_a_grant_of_the_node_goes_on() {
    let (list, mut node, said) = List::node();
    node.redeem = Some(takes(Credential::Grant));
    list.remove(identity(1).public());
    let mut granted = open(&node, 1, Some(signed_by(2))).await;
    let gone = open(&node, 3, None).await;
    list.remove(identity(3).public());
    node.door.changed();
    ends_whole(gone).await;
    passes(&mut granted.app, &mut granted.target).await;
    assert_eq!(list.times(&identity(1).public()), 0, "the list was asked of a session of a grant");
    assert_eq!(said.of(EVENT_ENDED).len(), 1);
}

/// A member that signs a credential for itself, or for a second key of its
/// own, keeps no session once the owner removes it. The credential of
/// another member lets its session go on, whoever has it.
#[tokio::test]
async fn a_session_by_a_credential_ends_with_its_issuer() {
    for credential in [Credential::Grant, Credential::Bearer] {
        let (list, mut node, said) = List::node();
        node.redeem = Some(takes(credential));
        let own = open(&node, 1, Some(signed_by(1))).await;
        let second = open(&node, 3, Some(signed_by(1))).await;
        let mut other = open(&node, 4, Some(signed_by(5))).await;
        list.remove(identity(1).public());
        // The list never held the key that has the other credential.
        list.remove(identity(4).public());
        assert_eq!(node.door.changed(), 3, "the open sessions of the door");
        ends_whole(own).await;
        ends_whole(second).await;
        passes(&mut other.app, &mut other.target).await;
        assert_eq!(list.times(&identity(3).public()) + list.times(&identity(4).public()), 0, "asked of the holder");
        let ended = said.of(EVENT_ENDED);
        assert_eq!(ended.len(), 2, "{credential:?}: {ended:?}");
        let issuer = format!("its credential of the issuer {}", identity(1).public());
        let of_second = ended.iter().find(|line| line.contains(&identity(3).public().to_string()));
        assert!(of_second.is_some_and(|line| line.contains(&issuer)), "{credential:?}: {ended:?}");
    }
}

/// The caller's own answer for the sessions of credentials: it gets the
/// issuer, the holder and the ask, for the node's own key too, and the
/// admission is not asked. So it can end the session of a removed holder
/// whose issuer stays, and refuse a new one with a credential of before.
#[tokio::test]
async fn the_caller_answers_for_the_issuer_and_the_holder_of_a_credential() {
    let (list, mut node, said) = List::node();
    node.redeem = Some(takes(Credential::Grant));
    let asked: Arc<Mutex<Vec<Vouch>>> = Arc::default();
    let kept = asked.clone();
    let removed: Arc<Mutex<Option<PublicKey>>> = Arc::default();
    let gone = removed.clone();
    node.vouched = Some(Arc::new(move |vouch: &Vouch| {
        kept.lock().unwrap().push(vouch.clone());
        if Some(vouch.holder) == *gone.lock().unwrap() { Err("the holder was removed".into()) } else { Ok(()) }
    }));
    let of_node = open(&node, 1, Some(signed_by(2))).await;
    let of_member = open(&node, 1, Some(signed_by(5))).await;
    let mut stays = open(&node, 3, Some(signed_by(2))).await;
    assert_eq!(std::mem::take(&mut *asked.lock().unwrap()).len(), 3, "one question as each session opens");
    *removed.lock().unwrap() = Some(identity(1).public());
    node.door.changed();
    ends_whole(of_node).await;
    ends_whole(of_member).await;
    passes(&mut stays.app, &mut stays.target).await;
    let vouch = |issuer: u8, holder: u8| Vouch {
        issuer: identity(issuer).public(),
        serial: None,
        holder: identity(holder).public(),
        ask: Ask::Target,
    };
    let asked = asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 3, "{asked:?}");
    for one in [vouch(2, 1), vouch(5, 1), vouch(2, 3)] {
        assert!(asked.contains(&one), "{one:?} in {asked:?}");
    }
    assert_eq!(list.asked(), []);
    let ended = said.of(EVENT_ENDED);
    assert!(ended.len() == 2 && ended.iter().all(|line| line.contains("the holder was removed")), "{ended:?}");
    // A credential that the holder did not use before.
    let (_app, app_end) = tokio::io::duplex(PIPE);
    let (cipher, session) = ends::operator_granted(app_end, identity(1), |_| Ok(()), None, Some(signed_by(5)));
    let operator = tokio::spawn(session);
    let open = || async { panic!("the target of a removed holder opened") };
    in_time("the end of the node", ends::serve_node::<_, DuplexStream, _, _>(cipher, &node, open)).await;
    let ended = in_time("the end of the operator", operator).await.unwrap();
    assert!(matches!(&ended, Err(Error::Refused(Refusal::Other(why))) if why == GRANT_REFUSED), "{ended:?}");
    let refused = said.of(EVENT_REFUSED);
    assert!(refused.len() == 1 && refused[0].contains("the holder was removed"), "{refused:?}");
}

/// The caller answers for the serial of a credential: the session of a
/// revoked one ends at the change, and one of the same issuer and holder with
/// another serial, or with none, goes on.
#[tokio::test]
async fn a_revoked_serial_ends_its_open_session() {
    let (_, mut node, said) = List::node();
    node.redeem = Some(takes(Credential::Grant));
    let revoked: Arc<Mutex<Vec<u64>>> = Arc::default();
    let list = revoked.clone();
    node.vouched = Some(Arc::new(move |vouch: &Vouch| match vouch.serial {
        Some(serial) if list.lock().unwrap().contains(&serial) => Err("the owner revoked it".into()),
        _ => Ok(()),
    }));
    let gone = open(&node, 1, Some(signed_as(2, 7))).await;
    let mut other = open(&node, 1, Some(signed_as(2, 8))).await;
    let mut none = open(&node, 1, Some(signed_by(2))).await;
    revoked.lock().unwrap().push(7);
    node.door.changed();
    ends_whole(gone).await;
    passes(&mut other.app, &mut other.target).await;
    passes(&mut none.app, &mut none.target).await;
    let ended = said.of(EVENT_ENDED);
    assert!(ended.len() == 1 && ended[0].contains("(serial 7) no more: the owner revoked it"), "{ended:?}");
}

/// A panic of the caller's function is a no: the session ends with its event.
#[tokio::test]
async fn a_check_that_panics_ends_the_session_with_an_event() {
    let (_, mut node, said) = List::node();
    let asked = std::sync::atomic::AtomicBool::new(false);
    node.admit = Arc::new(move |_: &PublicKey, _: &Ask| {
        assert!(!asked.swap(true, std::sync::atomic::Ordering::SeqCst), "the test's panic");
        Ok(())
    });
    let session = open(&node, 1, None).await;
    node.door.changed();
    ends_whole(session).await;
    let ended = said.of(EVENT_ENDED);
    assert!(ended.len() == 1 && ended[0].contains("panicked"), "{ended:?}");
}

/// A no while the target opens refuses the operator at once, with the words
/// of the door or of the credential, and the open is dropped.
#[tokio::test]
async fn a_key_removed_while_its_target_opens_is_refused() {
    refused_while_opening(None, Refusal::NotAllowed).await;
    refused_while_opening(Some(signed_by(1)), Refusal::Other(GRANT_REFUSED.into())).await;
}

/// The key 1 goes while the target of its session by `grant` opens: the
/// operator hears `refusal`.
async fn refused_while_opening(grant: Option<Vec<u8>>, refusal: Refusal) {
    let (list, mut node, said) = List::node();
    node.redeem = Some(takes(Credential::Grant));
    let (opening, opens) = oneshot::channel();
    let (mut dial, dialed) = oneshot::channel::<DuplexStream>();
    let (_app, app_end) = tokio::io::duplex(PIPE);
    let (cipher, session) = ends::operator_granted(app_end, identity(1), |_| Ok(()), None, grant);
    let operator = tokio::spawn(session);
    let serving = node.clone();
    let served = tokio::spawn(async move {
        let open = || async move {
            let _ = opening.send(());
            dialed.await.map_err(|e| e.to_string())
        };
        ends::serve_node(cipher, &serving, open).await;
    });
    in_time("the open of the target", opens).await.unwrap();
    list.remove(identity(1).public());
    node.door.changed();
    let ended = in_time("the end of the operator", operator).await.unwrap();
    assert!(matches!(&ended, Err(Error::Refused(heard)) if *heard == refusal), "{ended:?}");
    in_time("the end of the open", dial.closed()).await;
    in_time("the end of the node's task", served).await.unwrap();
    let refused = said.of(EVENT_REFUSED);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains(live_list::REMOVED), "{refused:?}");
    assert!(said.of(EVENT_IN).is_empty(), "a refused operator came in");
}

/// The change comes in the last step of the open, after the last look at the
/// door before the carry: the carry sees it as it starts.
#[tokio::test]
async fn a_change_as_the_target_opens_is_not_lost() {
    let (list, node, said) = List::node();
    let (ours, mut target) = tokio::io::duplex(PIPE);
    let (_app, app_end) = tokio::io::duplex(PIPE);
    let (cipher, session) = ends::operator(app_end, identity(1), |_| Ok(()));
    let operator = tokio::spawn(session);
    let serving = node.clone();
    let served = tokio::spawn(async move {
        let door = serving.door.clone();
        let open = || async move {
            list.remove(identity(1).public());
            door.changed();
            Ok::<_, String>(ours)
        };
        ends::serve_node(cipher, &serving, open).await;
    });
    let mut rest = Vec::new();
    in_time("the end of the target", target.read_to_end(&mut rest)).await.unwrap();
    in_time("the end of the node's task", served).await.unwrap();
    let ended = in_time("the end of the operator", operator).await.unwrap();
    assert!(matches!(ended, Err(Error::Cut)), "{ended:?}");
    assert_eq!((said.of(EVENT_IN).len(), said.of(EVENT_ENDED).len()), (1, 1));
}

/// The node's person says yes to a key that the owner removed meanwhile: no
/// target opens.
#[tokio::test]
async fn a_change_while_the_person_answers_opens_no_target() {
    let (list, mut node, said) = List::node();
    let door = node.door.clone();
    let asker: Arc<Asker> = Arc::new(move |question: Question| -> Answer {
        list.remove(question.key);
        door.changed();
        Box::pin(async { Ok(()) })
    });
    node.gate = Some(Gate::new(asker));
    let (_app, app_end) = tokio::io::duplex(PIPE);
    let (cipher, session) = ends::operator(app_end, identity(1), |_| Ok(()));
    let operator = tokio::spawn(session);
    let open = || async { panic!("the target of a removed key opened") };
    in_time("the end of the node", ends::serve_node::<_, DuplexStream, _, _>(cipher, &node, open)).await;
    let ended = in_time("the end of the operator", operator).await.unwrap();
    assert!(matches!(ended, Err(Error::Refused(Refusal::NotAllowed))), "{ended:?}");
    assert_eq!(said.of(EVENT_REFUSED).len(), 1);
}
