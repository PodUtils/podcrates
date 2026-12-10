use super::*;
use crate::open::Tried;
use crate::token::Origin;

fn failed(error: ConnectError) -> Missed {
    let attempt = Tried::unnoted("relay.example", OpenError::Connect { error, origin: Origin::Minted });
    Missed::Open(Failure { attempts: vec![attempt] })
}

fn refused(status: u16, body: &str) -> Missed {
    failed(ConnectError::Refused { status, body: body.into(), relay: false })
}

#[test]
fn a_refusal_that_a_new_link_gets_again_ends_the_session() {
    assert!(refused(403, "layer: missing or wrong token").is_final());
    assert!(refused(403, "forward: 10.0.0.1:22 not in the ALLOW list").is_final());
    assert!(refused(404, "/v1/layer/h/22: not found").is_final(), "a host that no longer serves the path");
    assert!(refused(401, "a key's signature").is_final());
    let offline = Missed::Open(Failure { attempts: vec![Tried::unnoted("r", OpenError::Offline)] });
    assert!(offline.is_final());
    let ended = || ConnectError::Ended("the carrier ended".into());
    assert!(failed(ended()).is_final() && Missed::Road(ended()).is_final(), "a stream that ended for good");
}

/// The way's refusal of the upgrade sends the links to the HTTP road;
/// the relay's own refusal and a host that is down do not.
#[test]
fn only_the_way_s_refusal_of_the_upgrade_takes_the_road() {
    let proxy = ConnectError::Refused {
        status: 403,
        body: "Forbidden: WebSocket upgrades are not allowed".into(),
        relay: false,
    };
    let at =
        |error| Failure { attempts: vec![Tried::unnoted("r", OpenError::Connect { error, origin: Origin::Minted })] };
    assert!(way_refused(&at(proxy)));
    assert!(way_refused(&at(ConnectError::Refused { status: 426, body: String::new(), relay: false })));
    assert!(!way_refused(&at(ConnectError::Refused {
        status: 403,
        body: "layer: missing or wrong token".into(),
        relay: false
    })));
    assert!(!way_refused(&at(ConnectError::Refused { status: 502, body: "bad gateway".into(), relay: false })));
    assert!(!way_refused(&Failure { attempts: vec![Tried::unnoted("r", OpenError::Offline)] }));
}

#[test]
fn a_host_that_is_down_or_slow_is_tried_again() {
    assert!(!refused(502, "relay: cannot reach h:22: connect failed").is_final());
    assert!(!refused(503, "relay: stopping").is_final());
    assert!(!refused(429, "slow down").is_final());
    let timeout = ConnectError::Timeout { step: "the WebSocket upgrade", after: std::time::Duration::from_secs(20) };
    assert!(!failed(timeout).is_final());
    let deadline = Missed::Open(Failure { attempts: vec![Tried::unnoted("r", OpenError::Deadline)] });
    assert!(!deadline.is_final());
}

#[test]
fn a_dialer_names_the_one_host_and_the_path_of_its_target() {
    let ctx = crate::testing::context();
    let new = |relay: Relay, host: &str, port: u16, trust: Trust| Dialer::new(&ctx, relay, host, port, trust);
    let relay = Relay { host: "relay.example".into(), port: 8443 };
    let dialer = new(relay.clone(), "2001:db8::1", 22, Trust::Default).unwrap();
    assert_eq!((dialer.relay(), dialer.path()), (&relay, "/v1/layer/2001:db8::1/22"));
    assert_eq!(dialer.target(), "[2001:db8::1]:22");
    assert!(dialer.relays.explicit, "the opener tries this host alone");
    assert!(new(relay.clone(), "a/b", 22, Trust::Default).is_err());
    let six = new(relay.clone(), "github.com", 22, Trust::Default).unwrap().with_family(Some(6));
    assert_eq!(six.path(), "/v1/layer/github.com/22?family=6");
    let any = new(relay, "github.com", 22, Trust::Default).unwrap().with_family(None);
    assert_eq!(any.path(), "/v1/layer/github.com/22");
}

/// Each link goes to the process that the offer names, the first too.
#[test]
fn a_dialer_for_an_offer_goes_to_the_host_that_it_names() {
    let asked = Relay { host: "relay.example.org".into(), port: 443 };
    let at = Relay { host: "relay-2.relay.example.org".into(), port: 443 };
    let ctx = crate::testing::context();
    let offer = Offer { layer: true, at: Some(at.clone()), ..Offer::default() };
    let dialer = Dialer::for_offer(&ctx, &asked, &offer, "github.com", 22, Trust::Default).unwrap();
    assert_eq!(dialer.relay(), &at);
    let unnamed = Offer { layer: true, ..Offer::default() };
    let named = Dialer::for_offer(&ctx, &asked, &unnamed, "github.com", 22, Trust::Default).unwrap();
    assert_eq!(named.relay(), &asked);
}

/// Only the far end's `REFUSE` of a new session for its room is one
/// that the contract's road may carry instead.
#[test]
fn only_a_busy_refusal_in_the_handshake_is_no_room() {
    let refused = |code| ClientError::Handshake(HandshakeError::Refused { code, reason: "256 MiB".into() });
    assert_eq!(no_room(&refused(RefuseCode::BUSY)), Some("256 MiB"));
    for code in [RefuseCode::UNKNOWN_SESSION, RefuseCode::BAD_PROOF, RefuseCode::OTHER, RefuseCode::PROTOCOL] {
        assert_eq!(no_room(&refused(code)), None, "{code}");
    }
    assert_eq!(no_room(&ClientError::Handshake(HandshakeError::Closed("busy".into()))), None);
    assert_eq!(no_room(&ClientError::Timeout), None);
}
