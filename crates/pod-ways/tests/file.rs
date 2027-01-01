mod support;
use pod_ways::{Facts, file::Rules};
use std::time::Duration;

fn roads() -> Vec<Facts> {
    ["derp", "iroh", "mail", "other"]
        .into_iter()
        .enumerate()
        .map(|(n, id)| Facts { kind: id.into(), public: id == "other", ..support::facts(id, n as u32, false) })
        .collect()
}

#[test]
fn the_private_manual_example_and_flags() {
    let text = include_str!("../MANUAL.md").split_once("```json\n").unwrap().1.split_once("```").unwrap().0;
    let (path, file) = pod_core::files::new_temp_file(&std::env::temp_dir(), "ways", ".json").unwrap();
    drop(file);
    std::fs::write(&path, text).unwrap();
    let known = roads();
    let rules = Rules::read(&path, &known).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Rules::read(&path, &known).is_err());
    }
    std::fs::remove_file(path).unwrap();
    let selected = rules.facts(&known);
    assert_eq!(selected.len(), 2);
    assert_eq!(selected[0], known[1]);
    assert_eq!(
        selected[1],
        Facts {
            rescue_only: true,
            session_bytes: Some(1 << 20),
            greeting_limit: Some(Duration::from_secs(3)),
            ..known[0].clone()
        }
    );
    assert_eq!(rules.servers("derp"), ["my-server"]);
    assert!(!rules.public());
    let flags = Rules::parse(r#"{"order":["mail"],"public":true,"limits":{"derp":{"bytes":2048}},"rescue_only":[],"servers":{"derp":["second"]}}"#, &known).unwrap();
    let combined = rules.with_flags(flags);
    let all = combined.facts(&known);
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].id, "mail");
    assert_eq!(all[1], Facts { session_bytes: Some(2048), rescue_only: false, ..selected[1].clone() });
    assert_eq!(combined.servers("derp"), ["second"]);
    assert!(Rules::default().public());
}

#[test]
fn errors_name_the_key_and_line() {
    for (body, key) in [
        (r#""unknown":0"#, "unknown"),
        (r#""public":"yes""#, "public"),
        (r#""order":["lost"]"#, "order"),
        (r#""servers":{"lost":[]}"#, "servers.lost"),
        (r#""limits":{"iroh":{"time":2}}"#, "time"),
        (r#""limits":{"iroh":{"bytes":-1}}"#, "bytes"),
        (r#""forbid":["derp"],"rescue_only":["derp"]"#, "rescue_only"),
        (r#""order":["iroh"],"forbid":["iroh"]"#, "forbid"),
        (r#""public":false,"public":true"#, "public"),
        (r#""order":["derp",]"#, "order"),
    ] {
        let why = Rules::parse(&format!("{{\n{body}}}"), &roads()).unwrap_err();
        assert!(why.contains(key) && why.contains("line 2"), "{why}");
    }
    assert!(Rules::parse("{} {}", &roads()).is_err());
    // No key of a file can write to the terminal.
    for body in [r#"{"\u001b[2Jorder":[]}"#, r#"{"limits":{"\u0007\u202eiroh":{}}}"#, r#"{"a\nb":0,"a\nb":0}"#] {
        let why = Rules::parse(body, &roads()).unwrap_err();
        assert!(!why.chars().any(|c| c.is_control() || c == '\u{202e}'), "{why:?}");
    }
    // A file that was cut anywhere gives an error, never the rules of a part.
    let whole = r#"{"forbid":["mail"],"limits":{"derp":{"bytes":2048}},"public":false}"#;
    assert!(Rules::parse(whole, &roads()).is_ok());
    for end in 0..whole.len() {
        assert!(Rules::parse(&whole[..end], &roads()).is_err(), "{end}");
    }
}

#[test]
fn a_road_needs_at_least_1024_bytes_or_none() {
    for bytes in [1, 1023] {
        let text = format!(r#"{{"limits":{{"derp":{{"bytes":{bytes}}}}}}}"#);
        let why = Rules::parse(&text, &roads()).unwrap_err();
        assert!(why.contains("limits.derp.bytes") && why.contains("1024"), "{why}");
    }
    for bytes in [0, 1024] {
        let rules = Rules::parse(&format!(r#"{{"limits":{{"derp":{{"bytes":{bytes}}}}}}}"#), &roads()).unwrap();
        assert_eq!(rules.facts(&roads())[0].session_bytes, Some(bytes));
    }
}
