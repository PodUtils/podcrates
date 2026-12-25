//! The sign that a pair's node serves the resumable layer (T-4527), in each
//! file of a pair: the store, the operator's file and the store of the
//! operators' parts keep it; a file of an older version says nothing of it,
//! and a pair with nothing said writes the file of before.
#![cfg(feature = "pair")]

use std::path::{Path, PathBuf};

use pod_relay::pair::{self, OperatorPart, Pair};
use pod_relay::relay::Relay;

const NAME: &str = "0123456789abcdef0123456789abcdef";
const TOKEN: &str = "testonlytoken00000000000000000000000000000000000000000000000000";
const EXPIRES: i64 = 4_000_000_000_000;

/// A pair of a relay's answer, which `said` ends, with the sign `layered`.
fn made(said: &str, layered: Option<bool>) -> Pair {
    let body = format!(
        r#"{{"name":"{NAME}","node_token":"{TOKEN}","connect_token":"{TOKEN}","stop_token":"{TOKEN}","expires":{EXPIRES}{said}}}"#
    );
    let relay = Relay { host: "relay.example.org".into(), port: 443 };
    let mut pair = pair::parse(&relay, body.as_bytes(), 0).expect("a pair");
    assert_eq!(pair.layered, None, "the relay does not say it");
    pair.layered = layered;
    pair
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pod-relay-pair-layered-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    pod_relay::cache::private_dir(&dir).unwrap();
    dir
}

/// A file of `text` that only its owner can read.
fn private(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// The value of `layered` in the JSON of `path`; none when it is not written.
fn written(path: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap().get("layered").cloned()
}

#[test]
fn each_file_of_a_pair_keeps_the_sign_and_does_not_write_one_that_is_not_stated() {
    let dir = scratch("files");
    let dirs = [dir.clone()];
    for (tag, layered) in [("yes", Some(true)), ("no", Some(false)), ("unsaid", None)] {
        let pair = made("", layered);
        let whole = pair::store_in_first(&dirs, tag, &pair).unwrap();
        let given = dir.join(format!("{tag}.json"));
        pair::write_operator_file(&given, &pair).unwrap();
        let kept = pair::part::store_in_first(&dirs, tag, &OperatorPart::of(&pair)).unwrap();
        for path in [&whole, &given, &kept] {
            assert_eq!(written(path), layered.map(serde_json::Value::from), "{}", path.display());
        }
        assert_eq!(pair::load_from(&dirs, tag).unwrap().unwrap().layered, layered, "{tag}");
        assert_eq!(pair::read_file(&whole).unwrap().layered, layered, "{tag}");
        assert_eq!(pair::part::load_from(&dirs, tag).unwrap().unwrap().layered, layered, "{tag}");
        // The operator's part of its own file, and of a whole pair.
        for path in [&given, &whole] {
            let part = pair::read_operator_file(path).unwrap();
            assert_eq!((part.layered, part.connect_token()), (layered, TOKEN), "{}", path.display());
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_of_an_older_version_says_nothing_of_the_layer() {
    let dir = scratch("old");
    let part = format!(r#""relay":"relay.example.org","name":"{NAME}","connect_token":"{TOKEN}","expires":{EXPIRES}"#);
    let dirs = [dir.clone()];
    let (whole, given) = (dir.join("pair-lab.json"), dir.join("operator-lab.json"));
    private(&whole, &format!(r#"{{{part},"node_token":"{TOKEN}","stop_token":"{TOKEN}"}}"#));
    private(&given, &format!("{{{part}}}"));
    assert_eq!(pair::read_file(&whole).unwrap().layered, None);
    assert_eq!(pair::load_from(&dirs, "lab").unwrap().unwrap().layered, None);
    assert_eq!(pair::part::load_from(&dirs, "lab").unwrap().unwrap().layered, None);
    for path in [&whole, &given] {
        let part = pair::read_operator_file(path).unwrap();
        assert_eq!(part.layered, None, "{}", path.display());
        assert_eq!(part.token_text().as_str(), TOKEN, "the bare token");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_sign_is_the_caller_s_and_debug_shows_it_with_no_token() {
    // A relay that says it is not heard.
    let pair = made(r#","layered":true"#, Some(true));
    let part = OperatorPart::of(&pair);
    for debug in [format!("{pair:?}"), format!("{part:?}")] {
        assert!(debug.contains("layered: Some(true)") && !debug.contains(TOKEN), "{debug}");
    }
    let (token, layered) = pair::read_token_text(&part.token_text()).unwrap();
    assert_eq!((token.as_str(), layered), (TOKEN, Some(true)));
}
