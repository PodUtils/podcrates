//! The text of a connect token with the mark of the resumable layer
//! (T-4527) at the relay role. An operator of a version that does not read
//! the mark sends the text as it is: the role refuses its upgrade, and the
//! node gets no session. The token that the reader takes out of the text
//! opens one.

mod reverse_harness;

use pod_relay::pair::{self, OperatorPart};
use pod_relay::reverse::{OperatorConfig, OperatorLimits, Wire, operator};
use pod_tls::Trust;
use pod_ws::client::ConnectError;
use reverse_harness::{LIMIT, Role, context, next_text};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_operator_that_does_not_read_the_mark_is_refused_and_opens_no_session() {
    let role = Role::start().await;
    let mut pair = role.pair();
    pair.layered = Some(true);
    let text = OperatorPart::of(&pair).token_text();
    let node = role.socket(&format!("/v1/node/{}", pair.name), pair.node_token()).await.expect("the node's socket");
    assert_eq!(next_text(&node).await["type"], "hello");

    let ctx = context();
    let config = OperatorConfig {
        relay: &role.relay,
        name: &pair.name,
        connect_token: &text,
        trust: &Trust::Default,
        ctx: &ctx,
        timeout: LIMIT,
        limits: OperatorLimits::default(),
        wire: Wire::PlainLoopback,
    };
    let (_app, leg) = tokio::io::duplex(1024);
    let Err(refused) = operator::run(&config, leg).await else { panic!("the role took the marked text") };
    assert!(matches!(&refused, ConnectError::Refused { status: 403, .. }), "{refused:?}");
    let said = format!("{refused} {refused:?} {:?}", role.events.lock().unwrap());
    assert!(!said.contains(pair.connect_token()), "a line holds the token");

    let (token, layered) = pair::read_token_text(&text).expect("the text of a token");
    assert_eq!((token.as_str(), layered), (pair.connect_token(), Some(true)));
    let (code, status) = role.http("GET", &format!("/v1/status/{}", pair.name), Some(token.as_str())).await;
    let status: serde_json::Value = serde_json::from_str(&status).expect("the status in JSON");
    assert_eq!((code, status["online"].as_bool(), status["sessions"].as_u64()), (200, Some(true), Some(0)), "{status}");

    // The node's first frame after its `hello` is the session of this one.
    let _operator = role.socket(&format!("/v1/connect/{}", pair.name), &token).await.expect("the operator's socket");
    assert_eq!(next_text(&node).await["type"], "open");
}
