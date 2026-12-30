//! The parts of the service token, their files, the hosts that get the
//! headers, and the class and the words of each refusal.

use super::*;

const ID: &str = "made-up-id.access";
const SECRET: &str = "made-up-secret-of-the-access-test";

fn value(v: &str) -> Given {
    Given { value: Some(Zeroizing::new(v.into())), file: None }
}

#[cfg(unix)]
fn file(path: PathBuf) -> Given {
    Given { value: None, file: Some(path) }
}

fn hosts(named: &[&str]) -> Vec<String> {
    named.iter().map(|h| h.to_string()).collect()
}

/// A private file of `text` in a new directory, which the caller removes.
#[cfg(unix)]
fn secret_file(name: &str, text: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-relay-access").unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    (dir, path)
}

/// Neither part: no token. One part: the other's variable is named, with
/// its file's.
#[test]
fn one_part_alone_names_the_missing_variable() {
    let names = Names::podssh();
    let none = Given::default();
    assert!(service_token(&names, &none, &none, &hosts(&["r.test"])).unwrap().is_none());
    let e = service_token(&names, &value(ID), &none, &hosts(&["r.test"])).unwrap_err();
    assert_eq!(
        e,
        AccessError::Missing {
            name: "PODSSH_CF_ACCESS_CLIENT_SECRET".into(),
            file_name: "PODSSH_CF_ACCESS_CLIENT_SECRET_FILE".into()
        }
    );
    let e = service_token(&names, &value("  "), &value(SECRET), &hosts(&["r.test"])).unwrap_err();
    assert!(e.to_string().contains("PODSSH_CF_ACCESS_CLIENT_ID or PODSSH_CF_ACCESS_CLIENT_ID_FILE"), "{e}");
    assert_eq!(Failure::from(&e).class, Class::Config);
}

/// The parts from files go to a named host alone, compared with no case,
/// no brackets and no last dot; no host named gives no token.
#[cfg(unix)]
#[test]
fn the_parts_from_files_go_to_a_named_host_alone() {
    let (dir, path) = secret_file("secret", &format!("{SECRET}\n"));
    let names = Names::podssh();
    let token = service_token(&names, &value(ID), &file(path.clone()), &hosts(&["Relay.Test."])).unwrap().unwrap();
    let headers = token.headers();
    let extra = headers.for_host("relay.test").unwrap();
    let got: Vec<(&str, &str)> = extra.iter().collect();
    assert_eq!(got, [(CLIENT_ID, ID), (CLIENT_SECRET, SECRET)]);
    assert!(headers.for_host("other.test").unwrap().is_empty(), "a host not named");
    assert!(headers.for_cleartext("relay.test").unwrap().is_empty(), "no road in cleartext");
    assert!(token.sent_to("RELAY.test") && !token.sent_to("relay.test.example"));
    assert!(service_token(&names, &value(ID), &file(path), &[]).unwrap().is_none(), "no host named");
    let v6 = service_token(&names, &value(ID), &value(SECRET), &hosts(&["[2001:db8::1]"])).unwrap().unwrap();
    assert!(v6.sent_to("2001:db8::1"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The value of a variable beats its file; a file that is not there, an
/// empty file, a file of two values and a file open to others are each a setting that names the
/// variable of the file, never a value.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_names_its_variable() {
    use std::os::unix::fs::PermissionsExt as _;
    let names = Names::podssh();
    let (dir, path) = secret_file("secret", SECRET);
    let gone = dir.join("not-there");
    let both = Given { value: Some(Zeroizing::new("from-the-variable".into())), file: Some(gone.clone()) };
    let token = service_token(&names, &value(ID), &both, &hosts(&["r.test"])).unwrap().unwrap();
    let extra = token.headers().for_host("r.test").unwrap();
    assert_eq!(extra.iter().nth(1), Some((CLIENT_SECRET, "from-the-variable")));
    let e = service_token(&names, &value(ID), &file(gone), &hosts(&["r.test"])).unwrap_err();
    assert!(matches!(&e, AccessError::File { file_name, .. } if file_name == "PODSSH_CF_ACCESS_CLIENT_SECRET_FILE"));
    std::fs::write(&path, "\n").unwrap();
    let e = service_token(&names, &file(path.clone()), &value(SECRET), &hosts(&["r.test"])).unwrap_err();
    assert!(e.to_string().starts_with("PODSSH_CF_ACCESS_CLIENT_ID_FILE: ") && e.to_string().contains("empty"), "{e}");
    std::fs::write(&path, format!("{SECRET}\nmore")).unwrap();
    let e = service_token(&names, &file(path.clone()), &value(SECRET), &hosts(&["r.test"])).unwrap_err();
    assert!(e.to_string().contains("more than one value") && !e.to_string().contains(SECRET), "{e}");
    std::fs::write(&path, SECRET).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let e = service_token(&names, &value(ID), &file(path), &hosts(&["r.test"])).unwrap_err();
    assert!(e.to_string().contains("open to other users") && !e.to_string().contains(SECRET), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A 401 or 403 where the headers went is `Refused`, and names the
/// variables to check; the gate's answer where none went names the
/// variables and the setting of the hosts; the relay's own 403 and another
/// error stay the relay's.
#[test]
fn a_refusal_of_the_gate_is_refused_and_names_the_variables() {
    let names = Names::podssh();
    let token = service_token(&names, &value(ID), &value(SECRET), &hosts(&["relay.test"])).unwrap().unwrap();
    let refused = |status, body: &str| ConnectError::Refused { status, body: body.into(), relay: false };
    let sent = refusal(&names, Some(&token), "relay.test", &refused(403, "Forbidden")).expect("the gate's");
    assert_eq!((sent.stage, sent.class), (Stage::WebSocket, Class::Refused));
    assert!(
        sent.text().contains("PODSSH_CF_ACCESS_CLIENT_SECRET (or PODSSH_CF_ACCESS_CLIENT_SECRET_FILE)"),
        "{}",
        sent
    );
    let gate = refused(302, "Found: https://team.cloudflareaccess.com/cdn-cgi/access/login/relay.test");
    let unsent = refusal(&names, Some(&token), "other.test", &gate).expect("the gate's");
    assert_eq!(unsent.class, Class::Refused);
    assert!(
        unsent.text().contains("PODSSH_CF_ACCESS_CLIENT_ID") && unsent.text().contains("--access-host"),
        "{unsent}"
    );
    assert!(refusal(&names, None, "other.test", &gate).is_some(), "no token at all");
    assert!(refusal(&names, None, "relay.test", &refused(403, "reverse: forbidden")).is_none());
    assert!(refusal(&names, Some(&token), "relay.test", &refused(502, "relay: cannot reach")).is_none());
    assert!(refusal(&names, Some(&token), "relay.test", &ConnectError::Tls("reset".into())).is_none());
    for shown in [sent.text().to_string(), unsent.text().to_string(), format!("{token:?}")] {
        assert!(!shown.contains(SECRET) && !shown.contains(ID), "{shown}");
    }
}
