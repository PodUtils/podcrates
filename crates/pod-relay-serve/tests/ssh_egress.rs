//! The forward road through its host's proxy, as podssh's tests of its role
//! run it (`relay_serve_contract.rs`, `relay_serve_ipv6.rs`), with a
//! stand-in proxy of the test's: a target reached by the CONNECT of its
//! checked address, or of its name where nothing is checked; the loopback
//! directly; the proxy's refusal as the road's `502` with its status, which
//! never names the proxy or its credentials; a target that the policy
//! refuses, before any connect; and an IPv6 target on a host with no IPv6
//! route out, which the proxy's way out decides. `/trace` names the leg of
//! the proxy by its kind, and says the proxy's refusal.

mod ssh_harness;

use base64::Engine as _;
use pod_relay_serve::ssh::{Egress, Ipv6Out};
use pod_ws::frame::OPCODE_BINARY;
use ssh_harness::proxy::StandIn;
use ssh_harness::{Role, greeting, next, refusal, token};

/// What a target of the test's says first, through the proxy or not.
const GREETING: &[u8] = b"SSH-2.0-through-the-proxy\r\n";

/// The road, its targets through a stand-in proxy that answers `status`
/// and carries each tunnel to a target of the test's; with private targets
/// when `private`, and the proxy's `userinfo` in its URL. The road, the
/// proxy, and the target's port.
async fn through(status: &'static str, private: bool, userinfo: &str) -> (Role, StandIn, u16) {
    let target = greeting("SSH-2.0-through-the-proxy\r\n").await;
    let stand_in = StandIn::start(status, target).await;
    let url = stand_in.url(userinfo);
    let egress = Egress::from_vars(|name| (name == "HTTPS_PROXY").then(|| url.clone())).expect("the proxy's URL");
    let role = Role::start(|ssh| {
        ssh.policy.private = private;
        ssh.egress = egress;
    })
    .await;
    (role, stand_in, target)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_goes_through_the_hosts_proxy_by_its_checked_address_or_by_its_name_where_nothing_is_checked() {
    let (role, stand_in, target) = through("200 Connection Established", true, "").await;
    let token = token();
    // Nothing is checked: the name goes as it came, for the proxy to resolve.
    let named = role.socket("/connect/target.invalid/22", &token).await;
    let named = named.expect("the name goes to the proxy, which reached the target");
    assert_eq!(next(&named).await, Some((OPCODE_BINARY, GREETING.to_vec())));
    let by_address = role.socket("/connect/10.255.255.1/22", &token).await.expect("an address through the proxy");
    assert_eq!(next(&by_address).await, Some((OPCODE_BINARY, GREETING.to_vec())));
    // `?dial=lazy`: the CONNECT once the client's first bytes came.
    let lazy = role.socket("/connect/2001:db8::7/22?dial=lazy", &token).await.expect("a lazy dial");
    lazy.send_binary(b"first").await.unwrap();
    assert_eq!(next(&lazy).await, Some((OPCODE_BINARY, GREETING.to_vec())));
    // `/trace` names the proxy's leg by its kind, never where the proxy is.
    let (status, body) = role.http("GET", "/trace?target=10.255.255.1:22", Some(token.as_str())).await;
    assert_eq!(status, 200, "{body}");
    let traced: serde_json::Value = serde_json::from_str(&body).unwrap();
    let leg = &traced["target"];
    assert_eq!((leg["road"].as_str(), leg["proxy"].as_str()), (Some("proxy"), Some("http")), "{body}");
    assert_eq!((leg["dialed"].as_str(), leg["address_family"].as_str()), (Some("10.255.255.1"), Some("4")), "{body}");
    assert_eq!(leg["banner"].as_str(), Some("SSH-2.0-through-the-proxy"), "{body}");
    assert!(!body.contains(&format!("127.0.0.1:{}", stand_in.port)), "{body}");
    let asked = [
        "CONNECT target.invalid:22 HTTP/1.1",
        "CONNECT 10.255.255.1:22 HTTP/1.1",
        "CONNECT [2001:db8::7]:22 HTTP/1.1",
        "CONNECT 10.255.255.1:22 HTTP/1.1",
    ];
    assert_eq!(stand_in.asked(), asked);
    // The loopback goes directly: no proxy reaches this host's.
    let local = role.socket(&format!("/connect/127.0.0.1/{target}"), &token).await.expect("the loopback");
    assert_eq!(next(&local).await, Some((OPCODE_BINARY, GREETING.to_vec())));
    assert_eq!(stand_in.asked().len(), asked.len(), "the loopback through the proxy");

    // The default policy: a public address, checked, is what the proxy is
    // asked for, never a name that the proxy could resolve otherwise.
    let (role, stand_in, _) = through("200 Connection Established", false, "").await;
    let public = role.socket("/connect/140.82.112.3/22", &token).await.expect("a public address through the proxy");
    assert_eq!(next(&public).await, Some((OPCODE_BINARY, GREETING.to_vec())));
    assert_eq!(stand_in.asked(), ["CONNECT 140.82.112.3:22 HTTP/1.1"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_proxys_refusal_is_the_roles_502_with_its_status_and_never_its_place_or_credentials() {
    // The user and the password are joined here, so that no URL with
    // credentials stands in the source for a scanner of secrets to report.
    let credentials = ["relayuser", "s3cret-word"].join(":");
    let (role, stand_in, _) = through("403 Forbidden", true, &format!("{credentials}@")).await;
    let (status, body) = refusal(role.socket("/connect/target.invalid/22", &token()).await);
    assert_eq!(status, 502, "{body}");
    assert!(body.contains("refused CONNECT target.invalid:22: 403 Forbidden"), "{body}");
    let at = format!("127.0.0.1:{}", stand_in.port);
    assert!(!body.contains(&at) && !body.contains("s3cret") && !body.contains("relayuser"), "{body}");
    // The owner's line names the proxy, never its credentials.
    role.until_said("proxy: the proxy").await;
    let events = role.events.lock().unwrap().join("\n");
    assert!(events.contains(&format!("the proxy {at} refused CONNECT target.invalid:22: 403")), "{events}");
    assert!(!events.contains("s3cret") && !events.contains("relayuser"), "{events}");
    // The proxy had them, as HTTP Basic.
    let basic = base64::engine::general_purpose::STANDARD.encode(&credentials);
    let heads = stand_in.heads();
    assert!(heads[0].contains(&format!("Proxy-Authorization: Basic {basic}\r\n")), "{heads:?}");
    // `/trace` says the proxy's refusal as it is.
    let (status, body) = role.http("GET", "/trace?target=target.invalid:22", Some(token().as_str())).await;
    assert_eq!(status, 200, "{body}");
    let traced: serde_json::Value = serde_json::from_str(&body).unwrap();
    let error = traced["target"]["error"].as_str().unwrap_or_default();
    assert!(error.contains("403 Forbidden") && !error.contains(&at), "{body}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_that_the_policy_refuses_is_refused_before_any_connect() {
    let (role, stand_in, _) = through("200 Connection Established", false, "").await;
    // A bad target by its form, as the contract answers it: 400.
    let table = [
        ("/connect/10.255.255.1/22", "private, loopback and link-local addresses are refused"),
        ("/connect/127.0.0.1/22", "private, loopback and link-local addresses are refused"),
        ("/connect/140.82.112.3/25", "port 25 is blocked"),
        ("/connect/db.internal/22", "db.internal is an internal-only name and is refused"),
    ];
    for (path, words) in table {
        let (status, body) = refusal(role.socket(path, &token()).await);
        assert_eq!(status, 400, "{path}: {body}");
        assert!(body.contains(words), "{path}: {body}");
    }
    assert!(stand_in.asked().is_empty(), "the proxy was asked: {:?}", stand_in.asked());
}

// A name that does not resolve and one that resolves into the road's own
// network get one answer, which names no address, so that a holder of a
// token cannot map the road's network by names; the operator's line keeps
// the cause.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_that_does_not_resolve_and_one_that_the_policy_refuses_answer_the_same() {
    let (role, stand_in, _) = through("200 Connection Established", false, "").await;
    let mut bodies = Vec::new();
    // `localhost` is a bad target by its form, before any resolver; the two
    // that a resolver answers keep the one answer.
    let (status, body) = refusal(role.socket("/connect/localhost/22", &token()).await);
    assert_eq!(status, 400, "{body}");
    for (host, family) in [("no-such-name.invalid", ""), ("140.82.112.3", "?family=6")] {
        let (status, body) = refusal(role.socket(&format!("/connect/{host}/22{family}"), &token()).await);
        assert_eq!(status, 403, "{host}: {body}");
        assert!(
            !body.contains("127.0.0.1") && !body.contains("::1") && !body.contains("not a public address"),
            "{body}"
        );
        bodies.push(body.replace(host, "TARGET"));
        // `/trace` asks no family: the public literal would be dialed.
        if family.is_empty() {
            let (status, trace) = role.http("GET", &format!("/trace?target={host}:22"), Some(&token())).await;
            assert!(
                status == 200 && !trace.contains("127.0.0.1") && !trace.contains("not a public address"),
                "{trace}"
            );
        }
    }
    assert!(bodies.windows(2).all(|w| w[0] == w[1]), "{bodies:?}");
    assert!(bodies[0].contains("not in the ALLOW list"), "{bodies:?}");
    // `refused STATUS` and the client's words, then the cause.
    let not_dialed = "refused 403 forward: no-such-name.invalid:22 not in the ALLOW list: this relay dials no \
                      address of it (no address";
    assert!(role.said(not_dialed), "{:?}", role.events.lock().unwrap());
    assert!(stand_in.asked().is_empty(), "the proxy was asked: {:?}", stand_in.asked());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn through_the_hosts_proxy_its_way_out_decides() {
    let target = greeting("SSH-2.0-through-the-proxy\r\n").await;
    let stand_in = StandIn::start("200 Connection Established", target).await;
    let url = stand_in.url("");
    let egress = Egress::from_vars(|name| (name == "HTTPS_PROXY").then(|| url.clone())).expect("the proxy's URL");
    let role = Role::start(|ssh| {
        ssh.policy.private = true;
        ssh.ipv6 = Ipv6Out::none();
        ssh.egress = egress;
    })
    .await;
    let lazy = role.socket("/connect/2001:db8::7/22?dial=lazy", &token()).await.expect("the proxy decides");
    lazy.send_binary(b"first").await.unwrap();
    assert_eq!(next(&lazy).await, Some((OPCODE_BINARY, GREETING.to_vec())));
    assert_eq!(stand_in.asked(), ["CONNECT [2001:db8::7]:22 HTTP/1.1"]);
    let doc = ssh_harness::relays(&role).await;
    assert!(doc["egress"]["ipv6"].is_null(), "the proxy's way out is not the road's to tell: {doc}");
}
