//! `vectors/middlewares.json` through `pod_relay_core::middleware`: each
//! list, judgement, state, order and shape of the file gives its result
//! here. A Worker in another language checks its own code against the same
//! file.

use pod_relay_core::middleware::{self, Middleware, Reason, Record, Relay, Settings, Table, plan, shape, shape::Own};
use serde_json::Value;

fn doc() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vectors/middlewares.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc: Value = serde_json::from_str(&text).expect("middlewares.json is JSON");
    assert_eq!(doc["part"], "middlewares");
    doc
}

fn each<'a>(doc: &'a Value, key: &str) -> &'a [Value] {
    let list = doc[key].as_array().unwrap_or_else(|| panic!("no list {key}"));
    assert!(!list.is_empty(), "the list {key} is empty");
    list
}

fn relay(v: &Value) -> Relay {
    match v["relay"].as_str() {
        Some("ssh") => Relay::Ssh,
        Some("ts") => Relay::Ts,
        Some("iroh") => Relay::Iroh,
        other => panic!("{}: the relay {other:?}", v["name"]),
    }
}

/// A reason of the file as the value that gives the same words.
fn reason(text: &str) -> Reason {
    let road = |name: &str| Relay::ALL.into_iter().map(Relay::road).find(|r| *r == name).expect("a road");
    match text {
        "timeout" => Reason::Timeout,
        "no answer" => Reason::NoAnswer,
        "not a JSON object" => Reason::NotJson,
        "ok is false" => Reason::NotOk,
        "paused" => Reason::Paused,
        _ => match text.split(' ').collect::<Vec<_>>().as_slice() {
            ["status", code] => Reason::Status(code.parse().expect("a status")),
            ["road", name, "is", "false"] => Reason::Road(road(name)),
            _ => panic!("the reason {text}"),
        },
    }
}

/// A probe of the file: `{ms}` or `{reason}`.
fn result(v: &Value) -> Result<u64, Reason> {
    match v["ms"].as_u64() {
        Some(ms) => Ok(ms),
        None => Err(reason(v["reason"].as_str().expect("ms or reason"))),
    }
}

fn want(v: &Value) -> Result<u64, String> {
    v["ms"].as_u64().ok_or_else(|| v["reason"].as_str().expect("ms or reason").to_string())
}

fn settings(doc: &Value) -> Settings {
    let settings: Settings = serde_json::from_value(doc["settings"].clone()).expect("settings");
    assert_eq!(settings, Settings::default(), "the file gives the default settings");
    settings
}

#[test]
fn each_list_vector_gives_its_hosts_or_its_error() {
    for v in each(&doc(), "lists") {
        let got = middleware::list(v["text"].as_str().expect("text"));
        match (got, v["error"].as_str()) {
            (Err(e), Some(kind)) => assert_eq!(e.kind(), kind, "{}", v["name"]),
            (Ok(list), None) => {
                let hosts: Vec<&str> = list.iter().map(|m| m.host.as_str()).collect();
                let want: Vec<&str> = v["hosts"].as_array().expect("hosts").iter().filter_map(Value::as_str).collect();
                assert_eq!(hosts, want, "{}", v["name"]);
            }
            (got, want) => panic!("{}: got {got:?}, want the error {want:?}", v["name"]),
        }
    }
}

#[test]
fn each_judge_vector_gives_its_time_or_its_reason() {
    let doc = doc();
    let settings = settings(&doc);
    for v in each(&doc, "judge") {
        let status = v["status"].as_u64().expect("status") as u16;
        let body = v["body"].as_str().expect("body").as_bytes();
        let elapsed = v["elapsed_ms"].as_u64().expect("elapsed_ms");
        let got = middleware::probe(status, body, elapsed, relay(v), &settings).map_err(|r| r.to_string());
        assert_eq!(got, want(v), "{}", v["name"]);
    }
    for v in each(&doc, "faster") {
        let got = middleware::faster(result(&v["first"]), result(&v["second"])).map_err(|r| r.to_string());
        assert_eq!(got, want(v), "{}", v["name"]);
    }
}

#[test]
fn each_state_vector_gives_its_state_after_each_probe() {
    let doc = doc();
    let settings = settings(&doc);
    for v in each(&doc, "states") {
        let mut record = Record::default();
        let probes = v["probes"].as_array().expect("probes");
        let states = v["states"].as_array().expect("states");
        assert_eq!(probes.len(), states.len(), "{}", v["name"]);
        for (probe, state) in probes.iter().zip(states) {
            record.observe(probe["at_ms"].as_u64().expect("at_ms"), result(probe), &settings);
            assert_eq!(Some(record.state.as_str()), state.as_str(), "{} at {}", v["name"], probe["at_ms"]);
        }
        assert_eq!(record.probe_ms(), v["probe_ms"].as_u64(), "{}", v["name"]);
        assert_eq!(record.probe_median_ms(), v["probe_median_ms"].as_u64(), "{}", v["name"]);
        assert_eq!(Some(record.samples.len() as u64), v["samples"].as_u64(), "{}", v["name"]);
    }
    for v in each(&doc, "due") {
        let record = Record { checked_ms: v["checked_ms"].as_u64(), ..Record::default() };
        let now = v["now_ms"].as_u64().expect("now_ms");
        assert_eq!(Some(record.due(now, &settings)), v["due"].as_bool(), "{}", v["name"]);
    }
}

fn names(entries: &[Value]) -> Vec<&str> {
    entries.iter().map(|e| e["name"].as_str().expect("a name")).collect()
}

fn texts(v: &Value) -> Vec<&str> {
    v.as_array().expect("a list").iter().map(|t| t.as_str().expect("text")).collect()
}

#[test]
fn each_order_vector_gives_its_order_and_its_shapes() {
    let doc = doc();
    let settings = settings(&doc);
    for v in each(&doc, "orders") {
        let name = &v["name"];
        let list: Vec<Middleware> = serde_json::from_value(v["list"].clone()).expect("list");
        let mut table = Table::default();
        for (mw, probes) in v["probes"].as_object().expect("probes") {
            for probe in probes.as_array().expect("probes") {
                table.observe(mw, probe["at_ms"].as_u64().expect("at_ms"), result(probe), &settings);
            }
        }
        let relay = relay(v);
        let plan = plan(&list, &table, relay, v["now_ms"].as_u64().expect("now_ms"));
        let own_values: Vec<Value> = v["own"].as_array().expect("own").clone();
        let own: Vec<Own> = serde_json::from_value(v["own"].clone()).expect("own");
        let order = match relay {
            Relay::Ssh => shape::ssh_pool(&plan, own_values.clone()),
            Relay::Ts => shape::ts_hosts(&plan, &own),
            Relay::Iroh => shape::iroh_hosts(&plan, &own),
        };
        assert_eq!(names(&order), texts(&v["order"]), "{name}: the order");
        let left: Vec<&str> = plan.left_out().map(|p| p.middleware.name.as_str()).collect();
        assert_eq!(left, texts(&v["left_out"]), "{name}: left out");
        let ranks: Vec<u64> = order.iter().map(|e| e["rank"].as_u64().expect("rank")).collect();
        assert_eq!(ranks, (0..order.len() as u64).collect::<Vec<_>>(), "{name}: ranks");
        for (key, got) in [("middlewares", shape::middlewares(&plan)), ("pool", Value::Array(order.clone()))] {
            if !v[key].is_null() {
                assert_eq!(got, v[key], "{name}: {key}");
            }
        }
        if !v["hosts"].is_null() {
            assert_eq!(Value::Array(order.clone()), v["hosts"], "{name}: hosts");
        }
        if !v["derp_map"].is_null() {
            let region = &v["derp_region"];
            let map =
                shape::derp_map(&plan, region["code"].as_str().expect("code"), region["name"].as_str().expect("name"));
            assert_eq!(map, v["derp_map"], "{name}: derp_map");
        }
        if !v["pinned"].is_null() {
            let pinned = shape::pin(order.clone(), v["pinned"]["relay"].as_str().expect("relay"));
            assert_eq!(names(&pinned), texts(&v["pinned"]["order"]), "{name}: pinned");
        }
        if !v["without_middlewares"].is_null() {
            let bare = shape::ssh_pool(&plan.clone().without_middlewares(), own_values);
            assert_eq!(names(&bare), texts(&v["without_middlewares"]), "{name}: without middlewares");
        }
    }
}
