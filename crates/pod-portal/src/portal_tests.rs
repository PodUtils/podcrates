//! The decision about a request with no socket: the order of the checks, the
//! targets by path and by header, and the settings that a start refuses.

use pod_core::http1::parse_request;

use super::*;
use crate::token::Form;

const TOKEN: &str = "a-made-up-token-of-a-test";
const UPGRADE: &str = "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
                       Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
const SHOWN: &str = "X-Lease: a-made-up-token-of-a-test\r\n";

fn settings() -> Settings {
    let targets = ["vm=127.0.0.1:2022", "host=127.0.0.1:2222"].map(|t| Target::parse(t, false).unwrap());
    Settings::new(Token::new("X-Lease", Form::Text, TOKEN).unwrap(), targets.to_vec())
}

fn asked(settings: &Settings, path: &str, fields: &str) -> Result<usize, Code> {
    let head = parse_request(format!("GET {path} HTTP/1.1\r\nHost: h\r\n{fields}\r\n").as_bytes()).unwrap();
    settings.admit(&head).map(|(target, _)| target).map_err(|refusal| refusal.code)
}

#[test]
fn the_path_or_the_header_names_the_target() {
    let settings = Settings { target_header: Some("X-Plane".into()), ..settings() };
    let good = format!("{SHOWN}{UPGRADE}");
    let named = |name: &str| format!("{good}X-Plane: {name}\r\n");
    for (path, fields, want) in [
        ("/ws", good.clone(), Ok(0)),
        ("/ws/", good.clone(), Ok(0)),
        ("/ws?a=b", good.clone(), Ok(0)),
        ("/ws/vm", good.clone(), Ok(0)),
        ("/ws/host", good.clone(), Ok(1)),
        ("/ws", named("host"), Ok(1)),
        ("/ws", named(""), Ok(0)),
        ("/ws/host", named("host"), Ok(1)),
        ("/ws/vm", named("host"), Err(Code::UnknownTarget)),
        ("/ws", named("other"), Err(Code::UnknownTarget)),
        ("/ws", format!("{}X-Plane: vm\r\n", named("vm")), Err(Code::UnknownTarget)),
        ("/ws/other", good.clone(), Err(Code::UnknownTarget)),
        ("/ws/vm/x", good.clone(), Err(Code::UnknownTarget)),
        ("/wsx", good.clone(), Err(Code::UnknownTarget)),
        ("/", good.clone(), Err(Code::UnknownTarget)),
    ] {
        assert_eq!(asked(&settings, path, &fields), want, "{path} {fields}");
    }
    let root = Settings { path: "/".into(), ..settings };
    assert_eq!(asked(&root, "/", &good), Ok(0));
    assert_eq!(asked(&root, "/host", &good), Ok(1));
}

/// A request with no token learns nothing: not the path, not the targets and
/// not that this is a WebSocket.
#[test]
fn the_token_comes_before_each_other_check() {
    let settings = settings();
    for (path, fields) in [("/ws", UPGRADE), ("/ws/other", UPGRADE), ("/other", ""), ("/ws", "")] {
        assert_eq!(asked(&settings, path, fields), Err(Code::Forbidden), "{path} {fields}");
    }
    assert_eq!(asked(&settings, "/ws", SHOWN), Err(Code::NotWebsocket));
    let old = format!("{SHOWN}{}", UPGRADE.replace(": 13", ": 8"));
    assert_eq!(asked(&settings, "/ws", &old), Err(Code::NotWebsocket));
}

/// An upgrade that a proxy in front could read another way is refused, after
/// its token is checked.
#[test]
fn an_upgrade_with_a_body_or_two_keys_is_refused() {
    let settings = settings();
    let empty = "Content-Length: 0\r\n";
    assert_eq!(asked(&settings, "/ws", &format!("{SHOWN}{UPGRADE}{empty}")), Ok(0), "an empty body is none");
    for more in [
        "Content-Length: 0\r\nContent-Length: 0\r\n",
        "Content-Length: 0\r\nTransfer-Encoding: chunked\r\n",
        "Content-Length: 0, 0\r\n",
        "Content-Length: 00\r\n",
        "Content-Length: +0\r\n",
        "Content-Length:\r\n",
        "Content-Length: 5\r\n",
        "Transfer-Encoding: chunked\r\n",
        "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
    ] {
        assert_eq!(asked(&settings, "/ws", &format!("{SHOWN}{UPGRADE}{more}")), Err(Code::NotWebsocket), "{more}");
        assert_eq!(asked(&settings, "/ws", &format!("{UPGRADE}{more}")), Err(Code::Forbidden), "{more}");
    }
}

#[test]
fn a_wrong_origin_and_a_wrong_token_give_one_answer() {
    let settings =
        Settings { origins: vec!["https://a.example".into(), "https://b.example:8443".into()], ..settings() };
    let with = |fields: &str| asked(&settings, "/ws", &format!("{fields}{UPGRADE}"));
    assert_eq!(with(&format!("{SHOWN}Origin: https://a.example\r\n")), Ok(0));
    assert_eq!(with(&format!("{SHOWN}Origin: https://b.example:8443\r\n")), Ok(0));
    for origin in ["", "Origin: https://b.example\r\n", "Origin: https://A.example\r\n", "Origin: null\r\n"] {
        assert_eq!(with(&format!("{SHOWN}{origin}")), Err(Code::Forbidden), "{origin}");
    }
    assert_eq!(with("Origin: https://a.example\r\n"), Err(Code::Forbidden));
    let any = Settings { origins: Vec::new(), ..settings.clone() };
    assert_eq!(asked(&any, "/ws", &format!("{SHOWN}Origin: https://c.example\r\n{UPGRADE}")), Ok(0));
}

#[test]
fn settings_that_disagree_are_a_usage_error() {
    assert!(settings().check().is_ok());
    let twice = [settings().targets, settings().targets].concat();
    for bad in [
        Settings { path: "ws".into(), ..settings() },
        Settings { path: "/w s".into(), ..settings() },
        Settings { path: "/ws?x".into(), ..settings() },
        Settings { targets: Vec::new(), ..settings() },
        Settings { targets: twice, ..settings() },
        Settings { target_header: Some("X Plane".into()), ..settings() },
        Settings { origins: vec!["a.example".into()], ..settings() },
        Settings { origins: vec!["https://a.example/".into()], ..settings() },
        Settings { max_connections: 0, ..settings() },
        Settings { ping: Duration::from_secs(60), ..settings() },
        Settings { stall_after: Duration::ZERO, ..settings() },
        Settings { max_message: MESSAGE_MOST + 1, ..settings() },
        Settings { max_message: 0, ..settings() },
    ] {
        assert_eq!(bad.check().unwrap_err().class, Class::Usage, "{bad:?}");
    }
}

/// Each setting that decides who gets in changes the digest, and another one
/// does not.
#[test]
fn the_entry_digest_covers_each_setting_that_lets_a_request_in() {
    let first = settings().entry_digest();
    let token = |header: &str, form, token: &str| Token::new(header, form, token).unwrap();
    let to = |targets: &[&str]| targets.iter().map(|t| Target::parse(t, false).unwrap()).collect::<Vec<_>>();
    let origins = |origins: &[&str]| origins.iter().map(|o| o.to_string()).collect::<Vec<_>>();
    let hex = "ab".repeat(32);
    let of_hex = Settings { token: token("X-Lease", Form::Hex, &hex), ..settings() };
    let mut seen = vec![first];
    for other in [
        Settings { path: "/other".into(), ..settings() },
        Settings { token: token("X-Lease", Form::Text, "another-made-up-token-of-a-test"), ..settings() },
        Settings { token: token("X-Other", Form::Text, TOKEN), ..settings() },
        Settings { token: Token::of_digest("X-Lease", Form::Text, &hex).unwrap(), ..settings() },
        Settings { token: Token::of_digest("X-Lease", Form::Hex, &hex).unwrap(), ..settings() },
        of_hex,
        Settings { origins: origins(&["https://a.example"]), ..settings() },
        Settings { origins: origins(&["https://b.example"]), ..settings() },
        Settings { target_header: Some("X-Plane".into()), ..settings() },
        Settings { targets: to(&["vm=127.0.0.1:2022"]), ..settings() },
        Settings { targets: to(&["host=127.0.0.1:2222", "vm=127.0.0.1:2022"]), ..settings() },
        Settings { targets: to(&["vm=127.0.0.1:2023", "host=127.0.0.1:2222"]), ..settings() },
        Settings { targets: to(&["vm=@/run/vm.json", "host=127.0.0.1:2222"]), ..settings() },
    ] {
        let digest = other.entry_digest();
        assert!(!seen.contains(&digest), "{other:?}");
        seen.push(digest);
    }
    let same = Settings { max_connections: 1, drain: Duration::from_secs(9), ..settings() };
    assert_eq!(same.entry_digest(), first);
    let two = |list: &[&str]| Settings { origins: origins(list), ..settings() }.entry_digest();
    assert_eq!(two(&["https://a.example", "https://b.example"]), two(&["https://b.example", "https://a.example"]));
}
