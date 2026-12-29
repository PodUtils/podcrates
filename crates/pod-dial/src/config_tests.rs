use super::*;

fn parse(json: &str) -> Result<Config, Error> {
    Config::parse(json.as_bytes(), &std::env::temp_dir())
}

/// The words of the refusal of `json`, which is of the class of a config.
fn refused(json: &str) -> String {
    let e = parse(json).map(drop).expect_err(json);
    assert_eq!((e.word(), e.exit_code()), ("config", 78), "{json}");
    e.to_string()
}

fn program() -> String {
    serde_json::to_string(&std::env::temp_dir().join("credentials")).unwrap()
}

#[test]
fn a_whole_config_is_read() {
    let json = format!(
        r#"{{"url": "wss://portal.example/ws", "origin": "https://portal.example", "ca_file": "ca.pem",
            "headers": {{"X-Token": {{"file": "token"}}}},
            "command": {{"run": [{}, "a b", "$HOME"], "headers": ["Cookie"], "variables": ["X"], "limit_seconds": 7,
                         "proof_seconds": 300}}}}"#,
        program()
    );
    let config = parse(&json).unwrap();
    let dir = std::env::temp_dir();
    assert_eq!(
        (config.shown().as_str(), config.origin.as_deref()),
        ("wss://portal.example/ws", Some("https://portal.example"))
    );
    assert_eq!(config.ca_file, Some(dir.join("ca.pem")));
    assert_eq!(config.files, [("X-Token", dir.join("token"))]);
    let command = &config.runs.as_ref().unwrap().command;
    assert_eq!(command.limit, Duration::from_secs(7));
    assert_eq!((&command.program, &command.dir), (&dir.join("credentials"), &dir));
    assert_eq!((&command.args[..], &command.headers[..]), (&["a b".to_string(), "$HOME".into()][..], &["Cookie"][..]));
    assert!(command.proof == Some(Duration::from_secs(300)) && command.variables == ["X"]);
}

#[test]
fn a_config_that_would_show_or_mix_up_a_secret_is_refused() {
    assert!(refused(r#"{"url": "wss://h/ws?token=x"}"#).contains("query"));
    assert!(refused(r#"{"url": "wss://user:word@h/ws"}"#).contains("password"));
    assert!(refused(r#"{"url": "ws://portal.example/ws"}"#).contains("cleartext"));
    for loopback in ["ws://127.0.0.1:80/ws", "ws://localhost/ws", "ws://[::1]:8080/ws"] {
        parse(&format!(r#"{{"url": "{loopback}"}}"#)).expect(loopback);
    }
    let twice = r#"{"url": "wss://h/", "headers": {"X-A": {"file": "a"}, "x-a": {"file": "b"}}}"#;
    assert!(refused(twice).contains("two sources"));
    assert!(refused(r#"{"url": "wss://h/", "headers": {"Origin": {"file": "a"}}}"#).contains("origin"));
    refused(r#"{"url": "wss://h/", "headers": {"X A": {"file": "a"}}}"#);
    refused(r#"{"url": "wss://h/", "origin": "https://h\r\nX: 1"}"#);
    refused(r#"{"url": "wss://h/", "unknown": 1}"#);
}

/// A secret in the wrong place is not in the words of the refusal.
#[test]
fn a_secret_in_the_config_is_refused_and_not_quoted() {
    let words = refused(r#"{"url": "wss://h/", "headers": {"X-A": "a-made-up-secret"}}"#);
    assert!(words.contains("line 1") && !words.contains("made-up"), "{words}");
}

#[test]
fn a_command_is_the_absolute_path_of_a_program_and_no_batch_file() {
    let of =
        |run: &str, more: &str| format!(r#"{{"url": "wss://h/", "command": {{"run": {run}, "headers": [{more}]}}}}"#);
    for run in ["[]", r#"["python3", "x"]"#, r#"["./x"]"#] {
        assert!(refused(&of(run, r#""Cookie""#)).contains("absolute"), "{run}");
    }
    let batch = serde_json::to_string(&[std::env::temp_dir().join("x.CMD")]).unwrap();
    assert!(refused(&of(&batch, r#""Cookie""#)).contains("shell"));
    assert!(refused(&of(&format!("[{}]", program()), "")).contains("no header"));
    for limit in [0, 301] {
        let more = format!(r#""Cookie"], "limit_seconds": {limit}, "variables": ["X""#);
        assert!(refused(&of(&format!("[{}]", program()), &more)).contains("limit_seconds"), "{limit}");
        let more = more.replace("limit", "proof").replace("301", "86401");
        assert!(refused(&of(&format!("[{}]", program()), &more)).contains("proof_seconds"), "{more}");
    }
}

/// Another user who can write the config chooses the command.
#[cfg(unix)]
#[test]
fn a_config_that_others_can_open_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = crate::testing::Dir::new("config-mode");
    let path = dir.file("portal.json", r#"{"url": "wss://h/ws"}"#);
    Config::read(&path).expect("a private file");
    for mode in [0o620, 0o604] {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        let e = Config::read(&path).map(drop).expect_err("a file of others");
        assert_eq!((e.word(), e.exit_code()), ("config", 78), "{e}");
    }
}
