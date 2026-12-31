//! `pod_relay_core::docs`: the documents of each relay and each kind of
//! host equal the files of `vectors/docs/`, each fact of the contract is in
//! them, a middleware names the close of its planned stop, and the `Host`
//! of a request picks the relay and the kind.

use std::path::{Path, PathBuf};

use pod_relay_core::contract::facts::{self, Deployment};
use pod_relay_core::contract::{iroh, ssh, ts};
use pod_relay_core::docs::{self, Files, Kind, Live, Site};
use pod_relay_core::middleware::{Plan, Reason, Relay, Settings, Table, plan, probe, shape};
use pod_relay_core::{stop, token};

const WRITE: &str = "run cargo test -p pod-relay-core --test docs -- --ignored write_the_generated_files";
/// The time of the first vector of the token.
const NOW_MS: u64 = 1_767_225_600_000;

fn deployments() -> Vec<Deployment> {
    let doc = serde_json::from_str(include_str!("../vectors/relay-facts.json")).expect("relay-facts.json is JSON");
    facts::deployments(&doc).expect("the facts of each deployment")
}

/// The table of a Worker: each middleware probed once at [`NOW_MS`] with
/// the time `ms`, or the reason of a failed probe.
fn table(relay: Relay, list: &Deployment, result: Result<u64, Reason>) -> Table {
    let settings = Settings::default();
    let mut table = Table::default();
    for m in &list.middlewares {
        let got = match &result {
            Ok(ms) => probe(200, br#"{"ok":true}"#, *ms, relay, &settings),
            Err(reason) => Err(reason.clone()),
        };
        table.observe(&m.name, NOW_MS, got, &settings);
    }
    table
}

/// The probe time of the middleware of each relay in the golden files: one
/// slow, one slow, one preferred.
fn probe_ms(relay: Relay) -> u64 {
    match relay {
        Relay::Ssh => 202,
        Relay::Ts => 190,
        Relay::Iroh => 65,
    }
}

fn file_name(relay: Relay, kind: Kind, index: bool) -> String {
    let kind = match kind {
        Kind::Worker => "worker",
        Kind::Middleware => "middleware",
    };
    let file = if index { "llms.txt" } else { "llms-full.txt" };
    format!("{}-{kind}.{file}", facts::name(relay))
}

/// The files of each relay on its Worker (with a plan) and on its first
/// middleware (with the live state of [`Live::of`]).
fn generated() -> Vec<(String, String)> {
    let all = deployments();
    let mut out = Vec::new();
    for d in &all {
        let table = table(d.relay, d, Ok(probe_ms(d.relay)));
        let plan = plan(&d.middlewares, &table, d.relay, NOW_MS);
        let worker = docs::site(&all, Some(&d.origin)).expect("the origin is a site");
        assert_eq!((worker.relay, worker.kind), (d.relay, Kind::Worker));
        let live = Live { plan: Some(&plan), ..Live::of(Kind::Worker, d.relay) };
        push(&mut out, d.relay, Kind::Worker, docs::files(&worker, &live));
        let host = &d.middlewares.first().expect("a middleware").host;
        let mw = docs::site(&all, Some(host)).expect("a middleware is a site");
        assert_eq!((mw.relay, mw.kind), (d.relay, Kind::Middleware));
        let live = Live { server: Some("podrelay 0.0.0"), ..Live::of(Kind::Middleware, d.relay) };
        push(&mut out, d.relay, Kind::Middleware, docs::files(&mw, &live));
    }
    out
}

fn push(out: &mut Vec<(String, String)>, relay: Relay, kind: Kind, files: Files) {
    out.push((file_name(relay, kind, true), files.index));
    out.push((file_name(relay, kind, false), files.full));
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("vectors/docs")
}

#[test]
fn the_files_of_vectors_docs_equal_the_model() {
    for (name, text) in generated() {
        let path = dir().join(&name);
        let held = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}; {WRITE}", path.display()));
        assert!(held == text, "{name} is not the document of the model; {WRITE}");
    }
}

#[test]
#[ignore = "writes vectors/docs"]
fn write_the_generated_files() {
    std::fs::create_dir_all(dir()).expect("vectors/docs");
    for (name, text) in generated() {
        std::fs::write(dir().join(name), text).expect("write a file");
    }
}

/// Each file is ASCII text with no control character but the new line, and
/// ends with one new line.
#[test]
fn each_document_is_ascii_with_no_control_character() {
    for (name, text) in generated() {
        assert!(text.bytes().all(|b| b == b'\n' || (0x20..0x7f).contains(&b)), "{name}");
        assert!(text.ends_with('\n') && !text.ends_with("\n\n\n"), "{name}");
    }
}

/// The full document of each relay holds each close and each limit of the
/// contract, so a change of a constant changes the document.
#[test]
fn each_fact_of_the_contract_is_in_the_full_document() {
    let files = generated();
    let full = |relay: Relay| {
        let name = file_name(relay, Kind::Worker, false);
        files.iter().find(|(n, _)| *n == name).map(|(_, t)| t.clone()).expect("a file")
    };
    let ssh_doc = full(Relay::Ssh);
    assert!(ssh_doc.contains("port 25 is blocked"));
    for c in ssh::FORWARD_CLOSES.iter().chain(ssh::REVERSE_CLOSES) {
        assert!(ssh_doc.contains(&format!("| {} | {} |", c.code, c.reason)), "{} {}", c.code, c.reason);
    }
    for fact in ["/v1/renew/<name>", ssh::reverse::REPLACE, ssh::reverse::NODE_AGE_HEADER] {
        assert!(ssh_doc.contains(fact), "{fact}");
    }
    // The Worker counts an upload and offers no end frame; a middleware does both.
    let name = file_name(Relay::Ssh, Kind::Middleware, false);
    let middleware = files.iter().find(|(n, _)| *n == name).map(|(_, t)| t.clone()).expect("a file");
    for doc in [&ssh_doc, &middleware] {
        assert!(doc.contains("`forward.taken` with the value `frame`") && doc.contains(r#""taken":"frame""#));
    }
    assert!(ssh_doc.contains("`/relays.json` has no `forward.end`") && !ssh_doc.contains(r#"{"type":"end"}"#));
    assert!(middleware.contains("`forward.end` with the value `frame`") && middleware.contains(r#"{"type":"end"}"#));
    assert!(ssh_doc.contains("`reverse_queue_bytes` 8388608"), "the queue that the Worker publishes");
    for (key, value) in ssh::LIMITS.named() {
        assert!(ssh_doc.contains(&format!("`{key}` {value}")), "{key}");
    }
    assert!(ssh_doc.contains(ssh::VERSION) && ssh_doc.contains(ssh::PROTOCOL));
    let ts_doc = full(Relay::Ts);
    for c in ts::CLOSES.iter().chain(ts::WORKER_CLOSES) {
        assert!(ts_doc.contains(&format!("| {} | {} |", c.code, c.reason)), "{} {}", c.code, c.reason);
    }
    for n in [ts::limits::FRAME_MAX_BYTES, ts::limits::PACKET_MAX_BYTES, ts::admit::LIVE_KEYS_MAX] {
        assert!(ts_doc.contains(&n.to_string()), "{n}");
    }
    let iroh_doc = full(Relay::Iroh);
    for s in iroh::SUBPROTOCOLS {
        assert!(iroh_doc.contains(s), "{s}");
    }
    assert!(iroh_doc.contains(&iroh::FRAME_MAX_BYTES.to_string()));
    for doc in [&ssh_doc, &iroh_doc] {
        assert!(doc.contains(&format!("{}.<expMs>.", token::PREFIX)));
        assert!(doc.contains("lives 72 h at most") && doc.contains("at most 72 h 5 min ahead"));
    }
}

/// The full document gives the limits in force on its host: no cap of bytes
/// by default, and the cap where the owner set one.
#[test]
fn the_full_document_gives_the_byte_caps_in_force() {
    let all = deployments();
    let site = docs::site(&all, Some("mw-lax-1.ssh.relay.ajam.dev")).expect("site");
    let text = |live: &Live<'_>| docs::files(&site, live).full;
    let none = text(&Live::of(Kind::Middleware, Relay::Ssh));
    assert!(none.contains("It has no cap of bytes.") && !none.contains("64 MiB"), "{none}");
    assert!(none.contains("`reverse_queue_bytes` 1048576"), "{none}");
    let limits = ssh::Limits {
        max_session_bytes: 64 << 20,
        max_reverse_session_bytes: 32 << 20,
        reverse_queue_bytes: 8 << 20,
        ..ssh::LIMITS
    };
    let capped = text(&Live { limits, ..Live::of(Kind::Middleware, Relay::Ssh) });
    assert!(capped.contains("or 64 MiB in the two directions together") && !capped.contains("no cap of bytes"));
    assert!(capped.contains("`max_session_bytes` 67108864") && capped.contains("`max_reverse_session_bytes` 33554432"));
    assert!(capped.contains("`reverse_queue_bytes` 8388608"), "{capped}");
}

/// The URLs of the table of `/relays.json` in the full document of the iroh
/// relay are the URLs of `shape::iroh_hosts` in their order.
#[test]
fn the_order_in_the_document_is_the_order_of_relays_json() {
    let all = deployments();
    let d = all.iter().find(|d| d.relay == Relay::Iroh).expect("iroh");
    for ms in [65, 400] {
        let table = table(Relay::Iroh, d, Ok(ms));
        let plan = plan(&d.middlewares, &table, Relay::Iroh, NOW_MS);
        let own = [shape::Own { name: "cloudflare".into(), host: d.origin.clone(), region: None }];
        let want: Vec<String> =
            shape::iroh_hosts(&plan, &own).iter().map(|e| e["url"].as_str().expect("url").to_string()).collect();
        let site = docs::site(&all, Some(&d.origin)).expect("site");
        let full = docs::files(&site, &Live { plan: Some(&plan), ..Live::of(Kind::Worker, Relay::Iroh) }).full;
        let got: Vec<String> = full
            .lines()
            .filter(|l| l.starts_with("| ") && l.as_bytes().get(2).is_some_and(u8::is_ascii_digit))
            .map(|l| l.split('`').nth(1).expect("a URL").to_string())
            .collect();
        assert_eq!(got, want, "{ms} ms");
    }
}

/// A `down` middleware is named with its reason and is not in the order.
#[test]
fn a_down_middleware_is_named_with_its_reason_and_left_out_of_the_order() {
    let all = deployments();
    let d = all.iter().find(|d| d.relay == Relay::Ts).expect("ts");
    let table = table(Relay::Ts, d, Err(Reason::Timeout));
    let plan: Plan<'_> = plan(&d.middlewares, &table, Relay::Ts, NOW_MS);
    let site = docs::site(&all, Some("TCP.ts.relay.ajam.dev")).expect("site");
    let files = docs::files(&site, &Live { plan: Some(&plan), ..Live::of(Kind::Worker, Relay::Ts) });
    let host = &d.middlewares[0].host;
    assert!(files.index.contains(&format!("`{host}`: `mw-lax-1` (us-west, LAX): **down** (timeout)")));
    assert!(!files.full.contains(&format!("| `wss://{host}/derp` |")), "a down middleware is out of the order");
    assert!(files.full.contains("| 0 | `wss://tcp.ts.relay.ajam.dev/derp` | cloudflare | fallback | - |"));
}

/// A middleware names the close of its planned stop in each table of
/// closes of the ssh relay and in the text of each relay; the Worker, which
/// has no planned stop, names it nowhere.
#[test]
fn a_middleware_names_the_close_of_a_planned_stop_and_the_worker_does_not() {
    let files = generated();
    let full = |relay: Relay, kind: Kind| {
        let name = file_name(relay, kind, false);
        files.iter().find(|(n, _)| *n == name).map(|(_, t)| t.clone()).expect("a file")
    };
    let row = format!("| {} | {} |", stop::CODE, stop::REASON);
    let ssh_doc = full(Relay::Ssh, Kind::Middleware);
    let forward = ssh_doc.split("## Forward close codes").nth(1).and_then(|t| t.split("\n## ").next()).unwrap();
    assert!(forward.contains(&row) && forward.contains("Connect again once it is back."), "{forward}");
    let ts_doc = full(Relay::Ts, Kind::Middleware);
    let frame = format!("`FrameRestarting`: connect again after {} ms", stop::derp::RECONNECT_MS);
    assert!(ts_doc.contains(&row) && ts_doc.contains(&frame), "{ts_doc}");
    assert!(full(Relay::Iroh, Kind::Middleware).contains("`1012 relay restarting` at a planned stop"));
    for relay in Relay::ALL {
        assert!(!full(relay, Kind::Worker).contains("1012"), "{relay:?}");
    }
    let all = deployments();
    let site = docs::site(&all, Some("mw-lax-1.ssh.relay.ajam.dev")).expect("site");
    let live = Live { reverse: true, ..Live::of(Kind::Middleware, Relay::Ssh) };
    let reverse = docs::files(&site, &live).full;
    let reverse = reverse.split("## Reverse close codes").nth(1).and_then(|t| t.split("\n## ").next()).unwrap();
    assert!(reverse.contains("| 1012 | relay restarting | either |"), "{reverse}");
    assert!(reverse.contains("| 1011 | node session cap | operator |"), "the limit of the node");
}

#[test]
fn the_host_of_a_request_picks_the_relay_and_the_kind() {
    let all = deployments();
    let ssh_seed = all[0].hosts.first().expect("a seed host of the ssh relay").clone();
    let cases = [
        ("tcp.ssh.relay.ajam.dev", Relay::Ssh, Kind::Worker),
        (ssh_seed.as_str(), Relay::Ssh, Kind::Worker),
        ("mw-lax-1.ssh.relay.ajam.dev:443", Relay::Ssh, Kind::Middleware),
        ("MW-LAX-1.TS.relay.ajam.dev", Relay::Ts, Kind::Middleware),
        ("iroh.relay.ajam.dev", Relay::Iroh, Kind::Worker),
    ];
    for (asked, relay, kind) in cases {
        let site = docs::site(&all, Some(asked)).unwrap_or_else(|| panic!("{asked}"));
        assert_eq!((site.relay, site.kind, site.host.as_str()), (relay, kind, asked.to_ascii_lowercase().as_str()));
    }
    for asked in [None, Some(""), Some("other.example"), Some("a b"), Some("x\r\nSet-Cookie: y")] {
        assert!(docs::site(&all, asked).is_none(), "{asked:?}");
    }
    assert_eq!(docs::authority(Some("a b")), docs::NO_HOST);
    assert_eq!(docs::authority(Some(&"a".repeat(262))), docs::NO_HOST);
    assert_eq!(docs::authority(Some(" [::1]:8443 ")), "[::1]:8443");
}

/// A host with a port keeps it in each URL and drops it from a UDP road.
#[test]
fn a_port_stays_in_each_url_and_leaves_a_udp_road() {
    let all = deployments();
    let d = all.iter().find(|d| d.relay == Relay::Iroh).expect("iroh");
    let site = Site::new(d, Kind::Middleware, Some("[::1]:8443"));
    assert_eq!(site.name(), "[::1]");
    let files = docs::files(&site, &Live::of(Kind::Middleware, Relay::Iroh));
    assert!(files.full.contains("wss://[::1]:8443/relay"));
    assert!(files.full.contains(&format!("| QUIC address discovery (UDP) | [::1]:{} |", iroh::QAD_PORT)));
    assert!(files.full.contains("This host: a middleware of the relay"));
}

/// A host that mints no token sends the client to the Worker host; an ssh
/// host with no reverse road names none of its paths.
#[test]
fn a_host_that_mints_no_token_names_the_worker() {
    let all = deployments();
    let site = docs::site(&all, Some("mw-lax-1.ssh.relay.ajam.dev")).expect("site");
    let live = Live { mint: false, ..Live::of(Kind::Middleware, Relay::Ssh) };
    let files = docs::files(&site, &live);
    assert!(files.index.contains("This host mints no token. Mint one at the Worker host `tcp.ssh.relay.ajam.dev`."));
    assert!(!files.full.contains("Mint a token |"));
    assert!(!files.full.contains("/v1/node/") && !files.full.contains("Reverse close codes"));
}

/// A host that serves some relays (the daemon of a middleware) writes the
/// documents of the site of the facts where its relay is on, else of the
/// relay that a label of its name names, else of its first relay; and the
/// facts that the crate holds are the vectors.
#[test]
fn a_host_that_serves_some_relays_picks_the_site_of_one_of_them() {
    let all = facts::own();
    assert_eq!(all, deployments(), "the facts that the crate holds are vectors/relay-facts.json");
    let both = [Relay::Ssh, Relay::Iroh];
    let cases = [
        ("mw-lax-1.iroh.relay.ajam.dev", &both[..], Relay::Iroh, Kind::Middleware),
        ("tcp.ssh.relay.ajam.dev", &both[..], Relay::Ssh, Kind::Worker),
        ("mw-lax-1.ts.relay.ajam.dev", &both[..], Relay::Ssh, Kind::Middleware),
        ("mw-new-9.iroh.example:8443", &both[..], Relay::Iroh, Kind::Middleware),
        ("localhost:8443", &both[..], Relay::Ssh, Kind::Middleware),
        ("localhost", &[Relay::Ts][..], Relay::Ts, Kind::Middleware),
    ];
    for (asked, on, relay, kind) in cases {
        let site = docs::site_on(&all, Some(asked), on).unwrap_or_else(|| panic!("{asked}"));
        assert_eq!((site.relay, site.kind), (relay, kind), "{asked}");
    }
    assert!(docs::site_on(&all, Some("localhost"), &[]).is_none(), "no relay is on");
}

/// `/relays.json` of the ts and iroh relays on a host with no plan (the
/// daemon of a middleware) names the hosts of the text documents, in their
/// order: a middleware that the list does not name first. The DERP map of
/// the ts relay is the Worker's; the iroh token is minted here where this
/// host mints, else at the Worker.
#[test]
fn relays_json_of_a_middleware_names_the_hosts_of_its_documents_in_their_order() {
    let all = deployments();
    let site = docs::site(&all, Some("mw-lax-1.ts.relay.ajam.dev")).expect("site");
    let live = Live::of(Kind::Middleware, Relay::Ts);
    let doc = docs::relays_json(&site, &live).expect("the ts shape");
    assert_eq!((&doc["service"], &doc["version"]), (&serde_json::json!(ts::SERVICE), &serde_json::json!(ts::VERSION)));
    assert_eq!((&doc["protocol"], &doc["subprotocol"]), (&serde_json::json!(ts::PROTOCOL), &serde_json::json!("derp")));
    assert_eq!(doc["origin"], "https://tcp.ts.relay.ajam.dev");
    assert_eq!(doc["docs"], "https://mw-lax-1.ts.relay.ajam.dev/llms.txt");
    assert_eq!(doc["derpMap"], "https://tcp.ts.relay.ajam.dev/derpmap.json");
    let first = &doc["hosts"][0];
    assert_eq!((&first["rank"], &first["name"], &first["kind"]), (&0.into(), &"mw-lax-1".into(), &"middleware".into()));
    assert_eq!((&first["region"], &first["colo"], &first["state"]), (&"us-west".into(), &"LAX".into(), &json_null()));
    let second = &doc["hosts"][1];
    assert_eq!((&second["name"], &second["kind"]), (&"cloudflare".into(), &"cloudflare".into()));
    assert!(second.get("state").is_none(), "{second}");
    let urls: Vec<&str> = doc["hosts"].as_array().unwrap().iter().map(|h| h["url"].as_str().unwrap()).collect();
    assert_eq!(urls, ["wss://mw-lax-1.ts.relay.ajam.dev/derp", "wss://tcp.ts.relay.ajam.dev/derp"]);
    let full = docs::files(&site, &live).full;
    // The rows of the table of the hosts in order: a rank, then a URL.
    let table: Vec<String> = full
        .lines()
        .filter(|l| l.starts_with("| ") && l.as_bytes().get(2).is_some_and(u8::is_ascii_digit))
        .filter_map(|l| l.split('`').nth(1).map(str::to_string))
        .collect();
    assert_eq!(table, urls, "the text and the JSON name the same hosts in the same order");
    // A middleware that the facts do not name: itself first, with its port.
    let site = docs::site_on(&all, Some("relay-1.iroh.example:8443"), &[Relay::Iroh]).expect("site");
    let minting = Live { mint: true, ..Live::default() };
    let doc = docs::relays_json(&site, &minting).expect("the iroh shape");
    let urls: Vec<&str> = doc["hosts"].as_array().unwrap().iter().map(|h| h["url"].as_str().unwrap()).collect();
    let want =
        ["https://relay-1.iroh.example:8443", "https://mw-lax-1.iroh.relay.ajam.dev", "https://iroh.relay.ajam.dev"];
    assert_eq!(urls, want);
    assert_eq!(doc["hosts"][0]["name"], "relay-1.iroh.example");
    assert_eq!(doc["token"]["mint"], "https://relay-1.iroh.example:8443/v1/mint");
    assert_eq!(doc["token"]["scope"], "iroh");
    let quiet = docs::relays_json(&site, &Live::default()).expect("the iroh shape");
    assert_eq!(quiet["token"]["mint"], "https://iroh.relay.ajam.dev/v1/mint", "the Worker mints");
    assert!(docs::derp_map_url(&site).is_none() && quiet.get("derpMap").is_none());
    let ssh = docs::site(&all, Some("mw-lax-1.ssh.relay.ajam.dev")).expect("site");
    assert!(docs::relays_json(&ssh, &Live::default()).is_none(), "the ssh shape is ssh::relays");
}

fn json_null() -> serde_json::Value {
    serde_json::Value::Null
}
