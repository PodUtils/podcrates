//! `layer.json`: the records of the resumable layer, its decoder's
//! refusals, and the secret and proofs of its handshake (`pod-session`).

use pod_session::decode::{DecodeError, Decoder};
use pod_session::record::{Acceptance, Hello, Opening, Record, RefuseCode, Role};
use pod_session::secret::{self, Claim, Exchange, Nonce, Proof, Prover, SessionId};
use serde_json::Value;

use crate::common::{array, bytes, hex, name, number, of_kind, small, strings, text, unhex};

/// The record that a vector's fields name.
fn record_of(v: &Value) -> Record {
    let f = &v["fields"];
    let hello = || Hello {
        version: small(f, "version"),
        role: Role(small(f, "role")),
        nonce: Nonce(array(f, "nonce")),
        features: strings(f, "features"),
    };
    match text(v, "record") {
        "GREETING" => Record::Greeting(hello()),
        "OPEN" => Record::Open {
            hello: hello(),
            opening: match text(f, "opening") {
                "new" => Opening::New { public: array(f, "public") },
                _ => Opening::Resume { id: SessionId(array(f, "id")) },
            },
        },
        "ACCEPT" => Record::Accept(match text(f, "acceptance") {
            "new" => Acceptance::New { id: SessionId(array(f, "id")), public: array(f, "public") },
            _ => Acceptance::Resume { offset: number(f, "offset"), proof: Proof(array(f, "proof")) },
        }),
        "PROOF" => Record::Proof { offset: number(f, "offset"), proof: Proof(array(f, "proof")) },
        "REFUSE" => Record::Refuse { code: RefuseCode(small(f, "code")), reason: text(f, "reason").into() },
        "DATA" => Record::Data { offset: number(f, "offset"), bytes: bytes(f, "bytes") },
        "ACK" => Record::Ack { offset: number(f, "offset") },
        "PING" => Record::Ping { value: number(f, "value") },
        "PONG" => Record::Pong { value: number(f, "value"), offset: number(f, "offset") },
        "CLOSE" => Record::Close { reason: text(f, "reason").into() },
        "RETIRE" => Record::Retire,
        "END" => Record::End { offset: number(f, "offset") },
        other => panic!("{}: no record {other}", name(v)),
    }
}

#[test]
fn each_record_encodes_to_its_bytes_and_decodes_to_its_fields() {
    for v in of_kind("layer", "record") {
        let record = record_of(&v);
        let wire = bytes(&v, "hex");
        assert_eq!(record.name(), text(&v, "record"), "{}", name(&v));
        assert_eq!(hex(&record.to_bytes().expect("a record of the table")), text(&v, "hex"), "{}", name(&v));
        let mut whole = Decoder::new();
        whole.push(&wire);
        assert_eq!(whole.next(), Ok(Some(record.clone())), "{}", name(&v));
        assert_eq!(whole.next(), Ok(None), "{}: nothing after it", name(&v));
        // Byte by byte: no record before its last byte, as a relay splits frames.
        let mut slow = Decoder::new();
        for (i, b) in wire.iter().enumerate() {
            slow.push(&[*b]);
            let got = slow.next();
            if i + 1 < wire.len() {
                assert_eq!(got, Ok(None), "{}: a record at byte {i}", name(&v));
            } else {
                assert_eq!(got, Ok(Some(record.clone())), "{}", name(&v));
            }
        }
    }
}

#[test]
fn each_refused_record_is_refused_as_the_page_says() {
    for v in of_kind("layer", "refused") {
        let mut decoder = Decoder::new();
        decoder.push(&bytes(&v, "hex"));
        let kind = match decoder.next() {
            Err(DecodeError::UnknownType(_)) => "unknown-type",
            Err(DecodeError::TooLong(_)) => "too-long",
            Err(DecodeError::Malformed { .. }) => "malformed",
            Ok(got) => panic!("{}: read {got:?}", name(&v)),
        };
        assert_eq!(kind, text(&v, "error"), "{}", name(&v));
    }
    for v in of_kind("layer", "partial") {
        let mut decoder = Decoder::new();
        decoder.push(&unhex(text(&v, "hex")));
        assert_eq!(decoder.next(), Ok(None), "{}: it waits for more", name(&v));
    }
}

#[test]
fn the_secret_and_each_proof_are_the_page_s() {
    for v in of_kind("layer", "secret") {
        let f = &v["fields"];
        let shared = array(f, "shared");
        let (client_public, far_public) = (array(f, "client_public"), array(f, "far_public"));
        let (far_nonce, client_nonce) = (Nonce(array(f, "far_nonce")), Nonce(array(f, "client_nonce")));
        let id = SessionId(array(f, "id"));
        let exchange = Exchange {
            shared: &shared,
            far_nonce: &far_nonce,
            client_nonce: &client_nonce,
            id: &id,
            client_public: &client_public,
            far_public: &far_public,
        };
        let made = secret::derive(&exchange);
        assert_eq!(hex(made.bytes()), text(&v, "secret"), "{}", name(&v));
        for p in v["proofs"].as_array().expect("proofs") {
            let offset = number(p, "offset");
            for (prover, side) in [(Prover::Client, "client"), (Prover::Far, "far")] {
                let claim = Claim { prover, id: &id, far_nonce: &far_nonce, client_nonce: &client_nonce, offset };
                let proof = secret::prove(&made, &claim);
                assert_eq!(hex(&proof.0), text(p, side), "{}: {side} at {offset}", name(&v));
                assert!(secret::verify(&made, &claim, &Proof(array(p, side))), "{}: {side}", name(&v));
            }
        }
    }
}

/// Forward one complete record. A second record stays in the pipe.
async fn forward(from: &mut tokio::io::DuplexStream, to: &mut tokio::io::DuplexStream) -> Record {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut decoder = Decoder::new();
    loop {
        let byte = from.read_u8().await.unwrap();
        decoder.push(&[byte]);
        to.write_u8(byte).await.unwrap();
        if let Some(record) = decoder.next().unwrap() {
            return record;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_byte_limit_close_exchanges_delivery_counts_in_order() {
    use pod_session::{Ask, End, GiveUp, OsEntropy, Settings, byte_limit, client, far, keep::Keeper};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};
    use tokio::time::timeout;

    let vector = of_kind("layer", "record").into_iter().find(|v| name(v) == "byte limit proof").unwrap();
    let reserved = number(&vector["fields"], "offset");
    assert_eq!(reserved, u64::MAX - 1);
    let settings = Settings::default();
    let keeper = Keeper::new(settings.resume_deadline);
    let (near, far_link) = duplex(4096);
    let (mut ours, mut theirs) = (OsEntropy, OsEntropy);
    let (c, accepted) = tokio::join!(
        client::start(near, Ask::New, settings, &mut ours),
        far::accept(far_link, Role::NODE, settings, &keeper.sessions, &mut theirs)
    );
    let c = c.unwrap();
    let established = c.established().unwrap();
    let (id, secret) = (established.id, secret::Secret::from_bytes(*established.secret.bytes()));
    let (mut app, driver) = duplex(64);
    let (mut target, service) = duplex(64);
    let first = async {
        tokio::select! {
            _ = c.run(driver) => panic!("early end"),
            () = async {
                app.write_all(b"up").await.unwrap();
                target.write_all(b"out").await.unwrap();
                let mut data = [0; 3];
                target.read_exact(&mut data[..2]).await.unwrap();
                assert_eq!(&data[..2], b"up");
                app.read_exact(&mut data).await.unwrap();
                assert_eq!(&data,b"out");
            } => {}
        }
    };
    let (_, lost) = tokio::join!(first, keeper.run_new(accepted.unwrap(), service));
    assert!(lost.end.resumable());

    let (near, mut a) = duplex(4096);
    let (mut b, far_link) = duplex(4096);
    let close = async { byte_limit::close(client::greeted(near).await.unwrap(), id, &secret, 3).await };
    let answer = async {
        let accepted = far::accept(far_link, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await.unwrap();
        keeper.run_resumed(accepted).await.unwrap()
    };
    let transcript = async {
        assert!(matches!(forward(&mut b, &mut a).await, Record::Greeting(_)));
        assert!(
            matches!(forward(&mut a,&mut b).await, Record::Open { hello, opening: Opening::Resume { id: old } } if old == id && hello.features.is_empty())
        );
        assert!(matches!(forward(&mut a,&mut b).await, Record::Proof { offset, .. } if offset == reserved));
        assert!(matches!(forward(&mut b, &mut a).await, Record::Accept(Acceptance::Resume { offset: 2, .. })));
        // Until the client ACK, the keeper sends neither replay nor its own ACK.
        assert!(timeout(Duration::from_millis(1), b.read_u8()).await.is_err());
        assert_eq!(forward(&mut a, &mut b).await, Record::Ack { offset: 3 });
        assert_eq!(forward(&mut b, &mut a).await, Record::Ack { offset: 2 });
        assert_eq!(a.read(&mut [0]).await.unwrap(), 0);
        assert_eq!(b.read(&mut [0]).await.unwrap(), 0);
    };
    let (count, ended, ()) =
        timeout(Duration::from_secs(2), async { tokio::join!(close, answer, transcript) }).await.unwrap();
    assert_eq!(count, Some(2));
    let End::GaveUp(why) = ended.end else { panic!("expected byte limit") };
    assert_eq!(why.cause, GiveUp::ByteLimit { delivered: 2, peer_delivered: Some(3) });
    assert_eq!(keeper.kept(), 0);
    assert_eq!(target.read(&mut [0]).await.unwrap(), 0);
}
