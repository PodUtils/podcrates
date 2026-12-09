use super::*;
use crate::cache::Cache;
use crate::failures::{Records, WEBSOCKET, order};
use crate::pool::{CachedPool, alternates, file_name, parse_limits, parse_pool, same_deployment};
use crate::relay::{RelayList, default_relay_host, select_relays};

/// A `/relays.json` of the ssh relay with middlewares (PodUtils/podssh#404).
const BODY: &[u8] = include_bytes!("../../tests/fixtures/pool/middlewares.json");

fn relay(host: &str) -> Relay {
    Relay { host: host.to_string(), port: 443 }
}

fn hosts(list: &[Relay]) -> Vec<&str> {
    list.iter().map(|r| r.host.as_str()).collect()
}

#[test]
fn each_entry_gives_its_kind_its_state_and_its_probe() {
    let read = entries(BODY);
    assert_eq!(read.len(), 8);
    let lax = Entry {
        host: "mw-lax-1.ssh.relay.ajam.dev".into(),
        kind: Kind::Middleware,
        state: State::Preferred,
        probe_ms: Some(42),
    };
    assert_eq!(read[0], lax);
    assert_eq!(read[1].probe_ms, Some(181), "a fraction is rounded");
    assert_eq!((read[3].kind, read[3].state, read[3].probe_ms), (Kind::Cloudflare, State::Other, None));
    assert_eq!(read[5].kind, Kind::Cloudflare, "an entry with no kind is a Worker");
    assert_eq!((read[6].state, read[6].probe_ms), (State::Slow, Some(910)));
    assert_eq!((read[7].state, read[7].probe_ms), (State::Other, None), "an odd word and an odd number");
    assert!(entries(b"not json").is_empty() && entries(br#"{"pool":3}"#).is_empty());
}

#[test]
fn the_preferred_middlewares_of_the_deployment_come_in_order() {
    let primary = default_relay_host();
    assert!(same_deployment(primary, "mw-lax-1.ssh.relay.ajam.dev"), "a middleware is of the deployment");
    assert_eq!(preferred(BODY, primary), ["mw-lax-1.ssh.relay.ajam.dev", "mw-fra-1.ssh.relay.ajam.dev"]);
    assert!(preferred(BODY, "relay.example.org").is_empty(), "another deployment's primary takes none");
    // The pool of the hosts reads the same body as before: the middlewares
    // are hosts of the pool, the primary and a stranger are not.
    let pool = parse_pool(BODY, primary).unwrap();
    assert_eq!(pool[..2], ["mw-lax-1.ssh.relay.ajam.dev", "mw-fra-1.ssh.relay.ajam.dev"]);
    assert!(!pool.iter().any(|h| h == primary || h.ends_with("attacker.example")));
}

#[test]
fn a_preferred_middleware_goes_first_and_the_rest_keep_their_order() {
    let list = vec![relay("tcp.ssh.relay.ajam.dev"), relay("a.ssh.relay.ajam.dev"), relay("mw-b.ssh.relay.ajam.dev")];
    let preferred = ["MW-B.ssh.relay.ajam.dev".to_string(), "mw-gone.ssh.relay.ajam.dev".to_string()];
    let placed = first(list.clone(), &preferred);
    assert_eq!(hosts(&placed), ["mw-b.ssh.relay.ajam.dev", "tcp.ssh.relay.ajam.dev", "a.ssh.relay.ajam.dev"]);
    assert_eq!(first(list.clone(), &[]), list, "no middleware: the list as it is");
    let names = names_first(vec!["a".into(), "mw".into()], &["mw".into(), "gone".into()]);
    assert_eq!(names, ["mw", "a"]);
}

/// The dial of the default list, from the cache that a refresh writes: the
/// preferred middlewares before the default host, which stays the primary;
/// one that failed lately goes last.
#[test]
fn the_dial_tries_the_preferred_middlewares_first_and_demotes_one_that_failed() {
    let dir = std::env::temp_dir().join(format!("pod-relay-middlewares-{}", std::process::id()));
    crate::cache::private_dir(&dir).unwrap();
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let primary = default_relay_host();
    let kept = CachedPool {
        fetched_ms: crate::pool::now_ms(),
        hosts: parse_pool(BODY, primary).unwrap(),
        limits: parse_limits(BODY),
        preferred: preferred(BODY, primary),
    };
    cache.store_file(&file_name(primary), &serde_json::to_vec(&kept).unwrap()).unwrap();
    assert_eq!(crate::pool::preferred(&cache, primary), kept.preferred);
    let list: RelayList = select_relays(None, None, &alternates(&cache, primary)).unwrap();
    assert_eq!(list.primary().host, primary, "the default host keys the caches");
    let ctx = crate::context::Context::new(crate::testing::way(), cache.clone());
    let placed = crate::rank_list::placed_now(&ctx, &list, "github.com:22").0;
    let want =
        ["mw-lax-1.ssh.relay.ajam.dev", "mw-fra-1.ssh.relay.ajam.dev", primary, "tcp-us-east-1.ssh.relay.ajam.dev"];
    assert_eq!(hosts(&placed), want);
    let mut records = Records::default();
    let failed = [("mw-lax-1.ssh.relay.ajam.dev".to_string(), "no answer".to_string())];
    records.update(WEBSOCKET, &failed, None, crate::pool::now_ms());
    let (tried, _) = order(WEBSOCKET, &placed, &records, crate::pool::now_ms());
    let tried: Vec<&str> = tried.iter().map(|&i| placed[i].host.as_str()).collect();
    assert_eq!(tried, [want[1], want[2], want[3], want[0]], "the failed middleware goes last");
    // A list that the user named keeps its order.
    let named = select_relays(Some(primary), None, &[]).unwrap();
    assert_eq!(hosts(&crate::rank_list::placed_now(&ctx, &named, "github.com:22").0), [primary]);
    let _ = std::fs::remove_dir_all(&dir);
}
