//! The writer and the reader of the middlewares of `/relays.json` agree:
//! `pod_relay_core::middleware` writes the `pool` of the ssh relay as a
//! Worker does, and `pod_relay::pool` reads it as the client does.

use pod_relay::default_relay_host;
use pod_relay::pool::middleware::{Kind, State, entries, preferred};
use pod_relay::pool::parse_pool;
use pod_relay_core::middleware::{self, Reason, Relay, Settings, Table, plan, shape};
use serde_json::json;

const NOW: u64 = 1_767_225_600_000;

const LIST: &str = r#"[
    {"name":"mw-lax-1","host":"mw-lax-1.ssh.relay.ajam.dev","region":"us-west","colo":"LAX","roads":["forward"]},
    {"name":"mw-fra-1","host":"mw-fra-1.ssh.relay.ajam.dev","region":"eu-central","colo":"FRA","roads":["forward"]},
    {"name":"mw-sin-1","host":"mw-sin-1.ssh.relay.ajam.dev","region":"ap-southeast","colo":"SIN","roads":["forward"]},
    {"name":"mw-nrt-1","host":"mw-nrt-1.ssh.relay.ajam.dev","roads":["forward"]}
]"#;

#[test]
fn the_client_reads_the_pool_that_the_core_writes() {
    let primary = default_relay_host();
    let (list, settings) = (middleware::list(LIST).expect("a list"), Settings::default());
    let mut table = Table::default();
    table.observe("mw-lax-1", NOW, Ok(90), &settings);
    table.observe("mw-fra-1", NOW, Ok(40), &settings);
    table.observe("mw-sin-1", NOW, Ok(420), &settings);
    table.observe("mw-nrt-1", NOW, Err(Reason::Timeout), &settings);
    let plan = plan(&list, &table, Relay::Ssh, NOW);
    let own = vec![
        json!({"name": "default", "host": primary}),
        json!({"name": "us-east-1", "host": "tcp-us-east-1.ssh.relay.ajam.dev"}),
    ];
    let body = json!({"pool": shape::ssh_pool(&plan, own), "middlewares": shape::middlewares(&plan)});
    let body = serde_json::to_vec(&body).expect("JSON");

    let read: Vec<_> = entries(&body).into_iter().map(|e| (e.host, e.kind, e.state, e.probe_ms)).collect();
    let mw = |host: &str, state, ms| (host.to_string(), Kind::Middleware, state, Some(ms));
    let worker = |host: &str| (host.to_string(), Kind::Cloudflare, State::Other, None);
    assert_eq!(
        read,
        [
            mw("mw-fra-1.ssh.relay.ajam.dev", State::Preferred, 40),
            mw("mw-lax-1.ssh.relay.ajam.dev", State::Preferred, 90),
            worker(primary),
            worker("tcp-us-east-1.ssh.relay.ajam.dev"),
            mw("mw-sin-1.ssh.relay.ajam.dev", State::Slow, 420),
        ]
    );
    assert_eq!(preferred(&body, primary), ["mw-fra-1.ssh.relay.ajam.dev", "mw-lax-1.ssh.relay.ajam.dev"]);
    let pool = parse_pool(&body, primary).expect("a pool");
    assert!(pool.iter().any(|h| h == "mw-sin-1.ssh.relay.ajam.dev"), "a slow middleware is a host of the pool");
    assert!(!pool.iter().any(|h| h == "mw-nrt-1.ssh.relay.ajam.dev"), "a down middleware is not");
}
