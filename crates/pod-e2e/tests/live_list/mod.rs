//! A node whose admission is a list that the test changes while sessions are
//! open, and its events.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{Event, Events};
use pod_e2e::Ask;
use pod_e2e::ends::{Admit, Credential, Issued, Node, Redeem, Redemption};
use pod_identity::{Identity, PublicKey};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The reason of the list's no.
pub const REMOVED: &str = "the owner removed it";
const LIMIT: Duration = Duration::from_secs(30);

/// The list: the keys that it lets in no more, and each question.
#[derive(Default)]
pub struct List {
    removed: Mutex<Vec<PublicKey>>,
    asked: Mutex<Vec<(PublicKey, Ask)>>,
}

impl List {
    /// A node of the key 2 whose admission is a new list, and what it says.
    pub fn node() -> (Arc<List>, Node, Said) {
        let (list, said) = (Arc::new(List::default()), Said::default());
        let (asked, kept) = (list.clone(), said.clone());
        let admit: Arc<Admit> = Arc::new(move |key: &PublicKey, ask: &Ask| asked.answer(key, ask));
        let events: Arc<dyn Events> = Arc::new(move |event: Event| kept.0.lock().unwrap().push(event));
        let node = Node { admit, ..Node::open_to_all(Arc::new(Identity::from_seed(&[2; 32])), events) };
        (list, node, said)
    }

    fn answer(&self, key: &PublicKey, ask: &Ask) -> Result<(), String> {
        self.asked.lock().unwrap().push((*key, ask.clone()));
        let removed = self.removed.lock().unwrap().contains(key);
        if removed { Err(REMOVED.into()) } else { Ok(()) }
    }

    /// The list alone: the node hears of it by its door.
    pub fn remove(&self, key: PublicKey) {
        self.removed.lock().unwrap().push(key);
    }

    /// What the list was asked, in its order.
    pub fn asked(&self) -> Vec<(PublicKey, Ask)> {
        self.asked.lock().unwrap().clone()
    }

    pub fn times(&self, key: &PublicKey) -> usize {
        self.asked().iter().filter(|(asked, _)| asked == key).count()
    }
}

/// A credential of the tests that the key of the seed `issuer` signed.
pub fn signed_by(issuer: u8) -> Vec<u8> {
    vec![issuer]
}

/// A [`signed_by`] with a serial.
pub fn signed_as(issuer: u8, serial: u8) -> Vec<u8> {
    vec![issuer, serial]
}

/// A node's check that takes each [`signed_by`] and [`signed_as`], as a `credential`.
pub fn takes(credential: Credential) -> Arc<Redeem> {
    Arc::new(move |_: &PublicKey, _: &Ask, blob: &[u8]| {
        let by = Identity::from_seed(&[blob[0]; 32]).public();
        let serial = blob.get(1).copied().map(u64::from);
        Redemption { credential, result: Ok(Issued { by, serial, line: "the credential of the tests".into() }) }
    })
}

/// The events of a node.
#[derive(Default, Clone)]
pub struct Said(Arc<Mutex<Vec<Event>>>);

impl Said {
    /// The texts of the events of `kind`.
    pub fn of(&self, kind: &str) -> Vec<String> {
        self.0.lock().unwrap().iter().filter(|event| event.kind == kind).map(|event| event.text.clone()).collect()
    }
}

/// `what`, within the limit of a test.
pub async fn in_time<F: Future>(what: &str, wait: F) -> F::Output {
    let limit = pod_testkit::host::scaled(LIMIT);
    tokio::time::timeout(limit, wait).await.unwrap_or_else(|_| panic!("{what} did not come within {limit:?}"))
}

/// Bytes from the operator's application to the far end of the target, and
/// back.
pub async fn passes(
    app: &mut (impl AsyncRead + AsyncWrite + Unpin),
    target: &mut (impl AsyncRead + AsyncWrite + Unpin),
) {
    let both = async {
        let mut got = [0u8; 4];
        app.write_all(b"ping").await.unwrap();
        target.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"ping");
        target.write_all(b"pong").await.unwrap();
        app.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"pong");
    };
    in_time("the bytes both ways", both).await;
}
