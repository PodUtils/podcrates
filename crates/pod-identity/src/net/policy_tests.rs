//! The policy of a node (PodUtils/podssh#428, ask 4): the wants of a node,
//! a route, an exit and a range beside a relay's mint, and the owner's
//! strict check of a policy, in the words of the caller.

use serde_json::{Value, json};

use super::policy::{self, Dest, Want, checked};
use super::{Doc, PROGRAM, Program};

const PODSSH: Program = Program { name: "podssh", update: "podssh update", clear: Some("podssh net policy clear") };

/// A net of four members (lab is an exit), with `policy`.
fn net(policy: Option<Value>, program: Program) -> Doc {
    let owner = ssh_key::PrivateKey::from(ssh_key::private::Ed25519Keypair::from_seed(&[7; 32]));
    let mut value = json!({
        "podssh-net": 1, "name": "home", "serial": 1, "issued": 1_793_577_600, "expires": 4_102_444_800_i64,
        "owner": owner.public_key().to_openssh().unwrap(), "requires": [],
        "members": [
            {"name": "lab", "key": "21".repeat(32), "roles": ["node", "exit"]},
            {"name": "laptop", "key": "31".repeat(32), "roles": ["node"]},
            {"name": "phone", "key": "41".repeat(32), "roles": ["node"]},
            {"name": "tv", "key": "51".repeat(32), "roles": ["node"]},
        ],
    });
    if let Some(policy) = policy {
        value["policy"] = policy;
    }
    Doc::parse_as(value.to_string().as_bytes(), program).unwrap()
}

#[test]
fn a_node_a_route_an_exit_and_a_range_are_reached_by_their_words() {
    let doc = net(
        Some(json!({
            "tags": {"servers": ["tv"]},
            "rules": [
                {"from": ["laptop"], "to": ["lab"]},
                {"from": ["phone"], "to": ["lab/web", "exit:lab", "10.0.0.0/8", "10.0.0.0/+8", "tag:servers"]},
            ],
        })),
        PROGRAM,
    );
    let at = |name: &str, want| policy::check(&doc, doc.member(name).unwrap(), want);
    let ten = "10.1.2.3".parse().unwrap();
    for want in [Want::Node { node: "lab", route: None }, Want::Node { node: "lab", route: Some("web") }] {
        assert!(at("laptop", want).is_ok(), "{want}");
    }
    assert!(at("laptop", Want::AnyOf("lab")).is_ok() && at("laptop", Want::Exit("lab")).is_err());
    assert!(at("laptop", Want::Relay(Some("lab"))).is_err(), "a node's word reaches no relay");
    assert!(at("phone", Want::Node { node: "lab", route: Some("web") }).is_ok());
    assert!(at("phone", Want::Node { node: "tv", route: None }).is_ok(), "the tag servers");
    for want in [Want::Exit("lab"), Want::Egress("lab"), Want::Addr(ten), Want::AnyOf("laptop")] {
        assert!(at("phone", want).is_ok(), "{want}");
    }
    let refused = |want| at("phone", want).unwrap_err();
    assert_eq!(
        refused(Want::Node { node: "lab", route: None }),
        "no rule of the net home's policy (serial 1) lets phone reach lab"
    );
    assert!(refused(Want::Node { node: "lab", route: Some("ssh") }).ends_with("reach lab/ssh"));
    assert!(refused(Want::Addr("11.0.0.1".parse().unwrap())).ends_with("reach 11.0.0.1"));
    assert!(refused(Want::Exit("tv")).ends_with("reach exit:tv"));
    assert!(at("tv", Want::AnyOf("lab")).unwrap_err().ends_with("lets tv reach any service of lab"));
    assert!(at("tv", Want::Egress("lab")).unwrap_err().ends_with("lets tv reach exit:lab or a range"));
    // A prefix with a sign is no range: the parser of `u8` takes one.
    assert_eq!(Dest::parse("10.0.0.0/+8"), Dest::Unknown);
}

#[test]
fn the_owner_s_check_refuses_each_word_that_it_does_not_read_in_the_caller_s_words() {
    let doc = net(None, PODSSH);
    let refusal = |policy: Value| checked(&policy, &doc).unwrap_err();
    let cases = [
        (json!([]), "the policy is not a JSON object of \"rules\" and \"tags\""),
        (json!({"rules": [], "when": 1}), "the policy's field \"when\" is not one that podssh reads: rules and tags"),
        (
            json!({"tags": {}}),
            "the policy has no \"rules\": a list of rules, or [] for none; podssh net policy clear removes it",
        ),
        (
            json!({"rules": [{"from": ["*"], "to": ["*"], "when": 1}]}),
            "rule 1: the field \"when\" is not one that podssh reads: from, to and note",
        ),
        (json!({"rules": [{"from": ["*"]}]}), "rule 1 needs a \"from\" and a \"to\", each a list of one word or more"),
        (
            json!({"rules": [{"from": ["a.b"], "to": ["*"]}]}),
            "rule 1: \"a.b\" is not who a rule is from: *, a member's name or tag:TAG",
        ),
        (
            json!({"rules": [{"from": ["*"], "to": ["x:y"]}]}),
            "rule 1: \"x:y\" is not what a rule reaches: *, NODE, NODE/ROUTE, tag:TAG, exit:NODE, exit:*, \
             relay:NODE, relay:* or a range ADDR/BITS",
        ),
        (json!({"rules": [{"from": ["tag:x"], "to": ["*"]}]}), "rule 1: the tag x is not in the policy's \"tags\""),
    ];
    for (policy, says) in cases {
        assert_eq!(refusal(policy), says);
    }
    let plain = net(None, PROGRAM);
    assert_eq!(
        checked(&json!({}), &plain).unwrap_err(),
        "the policy has no \"rules\": a list of rules, or [] for none"
    );
    let (read, said) = checked(
        &json!({"tags": {"t": ["ghost"]}, "rules": [{"from": ["nobody"], "to": ["exit:tv", "exit:ghost", "lab/web"]}]}),
        &doc,
    )
    .unwrap();
    assert_eq!(read.rules.len(), 1);
    assert_eq!(
        said,
        [
            "the tag t holds ghost, but the net home has no member ghost",
            "rule 1 is from nobody, but the net home has no member nobody",
            "rule 1 reaches exit:tv, but tv has no role exit",
            "rule 1 reaches exit:ghost, but the net home has no member ghost",
        ]
    );
    let (_, said) = checked(&json!({"rules": []}), &doc).unwrap();
    assert_eq!(said, ["the policy has no rule, so no member reaches another"]);
}
