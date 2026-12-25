//! The answers of a relay that a member checks: an older list, another
//! owner's, a body that was changed, and the refusals with their codes.

use base64::Engine as _;
use sha2::{Digest, Sha256};

use super::*;

/// This host's clock in the tests, in seconds.
const NOW: u64 = 1_500;

/// The list of the owner of the seed `seed`, as its owner signs one.
fn list(seed: u8, serial: u64) -> Put {
    let (owner, body) = (Identity::from_seed(&[seed; 32]), b"the body".to_vec());
    let listed = Listed {
        expires: 2_000,
        body: Sha256::digest(&body).into(),
        size: body.len() as u64,
        members: [[1; 32]].into(),
    };
    let index = Index { owner: owner.public().0, serial, issued: 1_000, list: Some(listed) }.to_text();
    let signature = owner.sign(&sshsig::to_sign(sshsig::NAMESPACE, index.as_bytes()));
    let blob = sshsig::blob(&owner.public().0, sshsig::NAMESPACE, &signature);
    Put { index, signature: base64::engine::general_purpose::STANDARD.encode(blob), body: Some(body) }
}

fn owner() -> OwnerId {
    owner_id(&Identity::from_seed(&[9; 32]).public())
}

/// The answer of a relay that says `serial` and gives `list`.
fn answer(serial: u64, list: &Put) -> Vec<u8> {
    let mut body = json!({ "serial": serial, "taken": 5, "now": 6, "changed": true });
    body.as_object_mut().unwrap().extend(list.json().as_object().unwrap().clone());
    body.to_string().into_bytes()
}

#[test]
fn a_new_list_is_checked_and_an_older_one_is_never_new() {
    let times = Times { serial: 7, taken_ms: 5, now_ms: 6 };
    let body = answer(7, &list(9, 7));
    assert!(
        matches!(read(&body, &owner(), false, 6, NOW), Ok(Got::Newer(t, got)) if t == times && got.put() == &list(9, 7))
    );
    assert!(matches!(read(&body, &owner(), false, 8, NOW), Ok(Got::Older(t)) if t == times));
    assert!(matches!(read(&body, &owner(), false, 7, NOW), Ok(Got::Same(_))));
    let same = br#"{"serial":7,"taken":5,"now":6,"changed":false}"#;
    assert!(matches!(read(same, &owner(), false, 7, NOW), Ok(Got::Same(t)) if t == times));
    assert!(
        matches!(read(same, &owner(), false, 6, NOW), Err(NetError::BadAnswer(_))),
        "nothing new, with another serial"
    );
    let gone = br#"{"serial":8,"taken":5,"now":6,"changed":false,"held":false,"deleted":true}"#;
    assert!(matches!(read(gone, &owner(), true, 7, NOW), Ok(Got::Gone { deleted: true, .. })));
    // To a member it is the word of the relay, and no deletion.
    assert!(matches!(read(gone, &owner(), false, 7, NOW), Ok(Got::None)));
}

/// A relay that lies about the serial would let the owner sign itself out of
/// its net: a serial higher than the time is refused in each answer.
#[test]
fn a_serial_that_no_owner_can_have_signed_is_refused() {
    let most = NOW + nets::AHEAD_S;
    let gone = |serial: u64| format!(r#"{{"serial":{serial},"taken":5,"now":6,"changed":false,"held":false}}"#);
    assert!(matches!(read(gone(most).as_bytes(), &owner(), true, 7, NOW), Ok(Got::Gone { .. })));
    assert!(matches!(read(gone(most + 1).as_bytes(), &owner(), true, 7, NOW), Err(NetError::BadAnswer(_))));
    let old = |serial: u64| format!(r#"{{"code":"old_serial","retry":false,"words":"no","serial":{serial}}}"#);
    let refused = |serial| accepted(response(409, &[], &old(serial)), NOW);
    assert!(matches!(refused(most), Err(NetError::Refused(why)) if why.serial == Some(most)));
    assert!(matches!(refused(9_007_199_254_740_990), Err(NetError::BadAnswer(_))));
}

/// The relay lost the record: the owner that lost its files too signs the
/// time as its serial, which is higher than the one that its members hold.
#[test]
fn an_unknown_serial_gives_the_owner_the_time() {
    let unknown = br#"{"unknown":true,"now":6,"changed":false,"held":false}"#;
    assert!(matches!(read(unknown, &owner(), true, 0, NOW), Ok(Got::Unknown { next: NOW })));
    assert!(matches!(read(unknown, &owner(), false, 7, NOW), Ok(Got::None)));
    let index = Index { owner: [3; 32], serial: NOW, issued: NOW, list: None };
    assert!(index.check().is_ok(), "the time is a serial that an index may have");
    for none in
        [r#"{"now":6,"changed":false,"held":false}"#, r#"{"serial":0,"taken":5,"now":6,"changed":false,"held":false}"#]
    {
        assert!(matches!(read(none.as_bytes(), &owner(), true, 0, NOW), Err(NetError::BadAnswer(_))), "{none}");
    }
}

/// A host whose clock is slow takes a list that its owner signed, also with a
/// serial that is the time of its issue: the signature proves the serial.
#[test]
fn a_slow_clock_takes_a_signed_list() {
    let slow = 1_000 - nets::AHEAD_S - 1;
    let (new, body) = (list(9, 1_000), answer(1_000, &list(9, 1_000)));
    let got = read(&body, &owner(), false, 7, slow);
    assert!(matches!(got, Ok(Got::Newer(times, got)) if times.serial == 1_000 && got.put() == &new));
    let same = br#"{"serial":1000,"taken":5,"now":6,"changed":false}"#;
    assert!(matches!(read(same, &owner(), false, 1_000, slow), Ok(Got::Same(_))));
}

/// A relay that lies: a list of another owner, a body that it changed, and a
/// list under another serial are each refused.
#[test]
fn a_list_that_its_owner_did_not_sign_is_refused() {
    let changed = Put { body: Some(b"another!".to_vec()), ..list(9, 7) };
    for (what, body) in [
        ("another owner", answer(7, &list(8, 7))),
        ("a changed body", answer(7, &changed)),
        ("another serial", answer(8, &list(9, 7))),
        ("no JSON", b"<html>".to_vec()),
    ] {
        assert!(matches!(read(&body, &owner(), false, 0, NOW), Err(NetError::BadAnswer(_))), "{what}");
    }
}

fn response(status: u16, headers: &[(&str, &str)], body: &str) -> Response {
    Response {
        status,
        reason: String::new(),
        headers: headers.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect(),
        body: body.as_bytes().to_vec(),
        url: String::new(),
    }
}

#[test]
fn a_refusal_says_whether_to_try_again() {
    let refused = |answer| match accepted(answer, NOW) {
        Err(NetError::Refused(refused)) => refused,
        other => panic!("{other:?}"),
    };
    let old = refused(response(409, &[], r#"{"code":"old_serial","retry":false,"words":"no","serial":9}"#));
    assert_eq!((old.code.as_str(), old.retry, old.serial), ("old_serial", false, Some(9)));
    let busy = refused(response(429, &[("retry-after", "7")], r#"{"code":"slow_down","retry":true,"words":"x"}"#));
    assert_eq!((busy.retry, busy.retry_after), (true, Some(7)));
    // A proxy on the way: no code, and the status decides.
    let proxy = refused(response(502, &[], "bad gateway"));
    assert_eq!((proxy.code.as_str(), proxy.retry), ("", true));
    assert!(matches!(accepted(response(404, &[], "not found"), NOW), Err(NetError::NotServed)));
    assert!(accepted(response(200, &[], "{}"), NOW).is_ok());
}

#[test]
fn the_pair_of_a_net_has_no_connect_token() {
    let token = "a".repeat(64);
    let body = format!(r#"{{"name":"p-a","node_token":"{token}","stop_token":"{token}","expires":5}}"#);
    let pair = pair_of(body.as_bytes()).unwrap();
    assert_eq!((pair.node_token(), pair.stop_token(), pair.connect_token()), (token.as_str(), token.as_str(), ""));
    assert!(pair_of(body.replace("p-a", "../x").as_bytes()).is_err());
    assert!(!format!("{pair:?}").contains(&token), "Debug shows no token");
}

#[test]
fn a_relay_offers_nets_by_its_document() {
    let offer = json!({ "nets": { "version": 1, "owner_keys": ["ssh-ed25519"] } });
    assert!(offered(&offer) && !offered(&json!({})) && !offered(&json!({ "nets": { "version": 2 } })));
}
