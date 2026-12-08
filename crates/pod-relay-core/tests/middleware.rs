//! The edges of `pod_relay_core::middleware` that the vectors do not hold:
//! the time of `checked`, the table as cache data, the probes that are due,
//! and the roads of a list.

use pod_relay_core::middleware::{self, Relay, Settings, State, Table, plan, shape};

const NOW: u64 = 1_767_225_600_000;

const LIST: &str = r#"[
    {"name":"mw-a","host":"mw-a.example","roads":["forward"]},
    {"name":"mw-b","host":"mw-b.example","roads":["derp","iroh"]},
    {"name":"mw-c","host":"mw-c.example"}
]"#;

#[test]
fn checked_has_the_form_of_to_iso_string() {
    assert_eq!(shape::rfc3339(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(shape::rfc3339(NOW), "2026-01-01T00:00:00.000Z");
    assert_eq!(shape::rfc3339(1_709_164_800_000), "2024-02-29T00:00:00.000Z");
    assert_eq!(shape::rfc3339(1_765_180_829_305), "2025-12-08T08:00:29.305Z");
    assert_eq!(shape::rfc3339(253_402_300_799_999), "9999-12-31T23:59:59.999Z");
}

#[test]
fn a_middleware_serves_the_roads_of_its_list_or_each_road() {
    let list = middleware::list(LIST).expect("a list");
    let serves = |relay| list.iter().filter(|m| m.serves(relay)).map(|m| m.name.as_str()).collect::<Vec<_>>();
    assert_eq!(serves(Relay::Ssh), ["mw-a", "mw-c"]);
    assert_eq!(serves(Relay::Ts), ["mw-b", "mw-c"]);
    assert_eq!(serves(Relay::Iroh), ["mw-b", "mw-c"]);
}

#[test]
fn only_a_middleware_of_the_road_with_no_fresh_probe_is_due() {
    let (list, settings) = (middleware::list(LIST).expect("a list"), Settings::default());
    let mut table = Table::default();
    let due = |table: &Table, now| {
        table.due(&list, Relay::Ssh, now, &settings).iter().map(|m| m.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(due(&table, NOW), ["mw-a", "mw-c"]);
    table.observe("mw-a", NOW, Ok(40), &settings);
    assert_eq!(due(&table, NOW + 1), ["mw-c"]);
    table.observe("mw-c", NOW, Err(middleware::Reason::NoAnswer), &settings);
    assert!(due(&table, NOW + settings.retry_ms - 1).is_empty(), "a down middleware waits too");
    assert_eq!(due(&table, NOW + settings.retry_ms), ["mw-a", "mw-c"]);
}

#[test]
fn the_table_is_cache_data_and_drops_the_names_out_of_the_list() {
    let (list, settings) = (middleware::list(LIST).expect("a list"), Settings::default());
    let mut table = Table::default();
    table.observe("mw-a", NOW, Ok(40), &settings);
    table.observe("mw-c", NOW, Err(middleware::Reason::Status(502)), &settings);
    table.observe("mw-gone", NOW, Ok(10), &settings);
    let text = serde_json::to_string(&table).expect("JSON");
    let back: Table = serde_json::from_str(&text).expect("the same table");
    assert_eq!(back, table);
    assert_eq!(back.record("mw-c").map(|r| (r.state, r.reason.as_deref())), Some((State::Down, Some("status 502"))));
    table.retain(&list);
    assert_eq!(table.records.keys().collect::<Vec<_>>(), ["mw-a", "mw-c"]);
}

#[test]
fn a_record_of_another_version_reads_with_defaults() {
    let table: Table = serde_json::from_str(r#"{"mw-a":{"state":"slow","extra":1}}"#).expect("a table");
    let record = table.record("mw-a").expect("a record");
    assert_eq!((record.state, record.samples.len(), record.checked_ms), (State::Slow, 0, None));
    let settings: Settings = serde_json::from_str(r#"{"slow_ms":750}"#).expect("settings");
    assert_eq!(settings, Settings { slow_ms: 750, ..Settings::default() });
}

#[test]
fn a_leave_slow_ms_under_slow_ms_acts_as_slow_ms() {
    let settings = Settings { slow_ms: 750, leave_slow_ms: 0, ..Settings::default() };
    let mut table = Table::default();
    table.observe("mw-a", NOW, Ok(700), &settings);
    assert_eq!(table.record("mw-a").map(|r| r.state), Some(State::Preferred));
    table.observe("mw-a", NOW + settings.window_ms + 1, Ok(750), &settings);
    assert_eq!(table.record("mw-a").map(|r| r.state), Some(State::Preferred), "750 is not over 750");
    table.observe("mw-a", NOW + 2 * settings.window_ms + 2, Ok(751), &settings);
    assert_eq!(table.record("mw-a").map(|r| r.state), Some(State::Slow));
}

#[test]
fn the_middlewares_list_names_a_middleware_with_no_probe_as_unknown() {
    let list = middleware::list(LIST).expect("a list");
    let table = Table::default();
    let plan = plan(&list, &table, Relay::Iroh, NOW);
    let shown = shape::middlewares(&plan);
    let states: Vec<&str> = shown.as_array().expect("a list").iter().filter_map(|m| m["state"].as_str()).collect();
    assert_eq!(states, ["unknown", "unknown"]);
    assert_eq!(shown[0]["checked"], serde_json::Value::Null);
    assert_eq!(shown[0]["cached"], false);
    assert!(plan.preferred.is_empty() && plan.slow.is_empty());
}
