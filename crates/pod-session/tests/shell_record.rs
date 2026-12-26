//! The record of a shell session that a reboot keeps (T-3017): its round
//! trip, its bounds, its refusals, and a store of three records read again
//! by a new process.

use std::path::{Path, PathBuf};

use pod_session::shell::{Exit, MAX_ENV, MAX_NAME, MAX_REPLAY, MAX_VAR_VALUE, Record, Refused, Store, VERSION};

/// A scratch directory that goes away with the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("pod-session-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        pod_core::files::private_dir(&dir).unwrap();
        Scratch(dir)
    }
    fn store(&self) -> PathBuf {
        self.0.join("store")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The absolute path `path` of a Unix system; on Windows, the same path on a
/// drive: `/srv` is relative to the drive of the process there.
fn abs(path: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) { format!("C:{path}") } else { path.to_owned() })
}

fn full(name: &str, cwd: &Path) -> Record {
    let mut r = Record::new(name, cwd, 24, 80).unwrap();
    r.allow_env(
        &["TERM", "LANG", "SSH_AUTH_SOCK"],
        [("TERM", "xterm"), ("SECRET", "no"), ("LANG", "C.UTF-8")].map(|(k, v)| (k.to_owned(), v.to_owned())),
    )
    .unwrap();
    r.push_replay(b"\x1b[2Jhello\r\n$ ");
    r.exit = Some(Exit::Code(3));
    r.agent_socket = Some(abs("/run/user/1000/podssh/agent-a.sock"));
    r
}

#[test]
fn a_record_round_trips_with_each_field() {
    let mut r = full("work", &abs("/srv/work"));
    assert_eq!(r.env, [("TERM".into(), "xterm".into()), ("LANG".into(), "C.UTF-8".into())]);
    assert_eq!(Record::decode(&r.encode().unwrap()).unwrap(), r);
    r.exit = Some(Exit::Signal(9));
    r.agent_socket = None;
    r.replay = (0..=255u8).collect();
    assert_eq!(Record::decode(&r.encode().unwrap()).unwrap(), r);
}

#[test]
fn the_replay_keeps_its_last_bytes_at_the_bound() {
    let mut r = Record::new("a", abs("/"), 1, 1).unwrap();
    r.push_replay(&vec![b'x'; MAX_REPLAY - 2]);
    r.push_replay(b"abcd");
    assert_eq!(r.replay.len(), MAX_REPLAY);
    assert!(r.replay.ends_with(b"xxabcd"[..].as_ref()) && r.replay.starts_with(b"xx"));
    r.push_replay(&vec![b'y'; MAX_REPLAY + 10]);
    assert_eq!(r.replay, vec![b'y'; MAX_REPLAY]);
    assert!(r.encode().is_ok());
    r.replay.push(0);
    assert_eq!(r.check(), Err(Refused::Bound("replay")));
}

#[test]
fn each_field_has_a_bound() {
    let bad_name = |n: &str| Record::new(n, abs("/"), 1, 1).unwrap_err();
    for n in ["", ".hidden", "a/b", "a b", &"n".repeat(MAX_NAME + 1)] {
        assert_eq!(bad_name(n), Refused::Bound("name"), "{n:?}");
    }
    assert_eq!(Record::new("a", "relative", 1, 1), Err(Refused::Bound("cwd")));
    assert_eq!(Record::new("a", abs("/"), 0, 1), Err(Refused::Bound("size")));
    let mut r = Record::new("a", abs("/"), 1, 1).unwrap();
    r.agent_socket = Some(abs(&format!("/{}", "s".repeat(120))));
    assert_eq!(r.check(), Err(Refused::Bound("agent_socket")));
    r.agent_socket = None;
    let vars = |n: usize| (0..n).map(|i| (format!("V{i}"), String::new()));
    assert!(r.allow_env(&["X"], [("X".into(), "v".repeat(MAX_VAR_VALUE + 1))]).is_err());
    assert!(r.env.is_empty(), "a refused set leaves the old environment");
    let names: Vec<String> = vars(MAX_ENV + 1).map(|(k, _)| k).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(r.allow_env(&names, vars(MAX_ENV + 1)), Err(Refused::Bound("env")));
    assert!(r.allow_env(&names, vars(MAX_ENV)).is_ok());
    r.env = vec![("1BAD".into(), "x".into())];
    assert_eq!(r.check(), Err(Refused::Bound("env")));
}

#[test]
fn a_file_of_another_version_or_cut_short_or_damaged_is_refused() {
    let good = full("a", &abs("/")).encode().unwrap();
    let text = String::from_utf8(good.clone()).unwrap();
    let newer = text.replace(&format!("\"version\":{VERSION}"), "\"version\":2");
    assert_eq!(Record::decode(newer.as_bytes()), Err(Refused::Version(2)));
    assert_eq!(Refused::Version(2).to_string().lines().count(), 1);
    for cut in [1, good.len() / 2, good.len() - 2] {
        assert_eq!(Record::decode(&good[..cut]), Err(Refused::CutShort), "cut at {cut}");
    }
    assert!(matches!(Record::decode(b"[1]"), Err(Refused::Damaged(_))));
    assert!(matches!(Record::decode(b"{\"version\":1}"), Err(Refused::Damaged(_))));
    let odd = text.replace("\"replay\":\"", "\"replay\":\"0");
    assert!(matches!(Record::decode(odd.as_bytes()), Err(Refused::Damaged("replay"))));
    let huge = text.replace("\"rows\":24", "\"rows\":70000");
    assert!(matches!(Record::decode(huge.as_bytes()), Err(Refused::Damaged("rows"))));
}

#[cfg(unix)]
#[test]
fn a_file_open_to_others_or_of_another_name_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new("open");
    let store = Store::open(&s.store()).unwrap();
    store.save(&full("a", &abs("/"))).unwrap();
    let file = s.store().join("a.session");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(store.load("a").is_ok());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(store.load("a"), Err(Refused::File(_))));
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::copy(&file, s.store().join("b.session")).unwrap();
    std::fs::set_permissions(s.store().join("b.session"), std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(store.load("b"), Err(Refused::Damaged(_))));
}

#[test]
fn three_records_come_back_after_a_restart_of_the_process() {
    let s = Scratch::new("three");
    let dirs: Vec<PathBuf> = ["one", "two", "three"].iter().map(|d| s.0.join(d)).collect();
    for d in &dirs {
        std::fs::create_dir(d).unwrap();
    }
    {
        let store = Store::open(&s.store()).unwrap();
        for (i, d) in dirs.iter().enumerate() {
            let mut r = full(&format!("s{i}"), d);
            r.rows = 20 + i as u16;
            store.save(&r).unwrap();
        }
        store.save(&full("s1", &dirs[1])).unwrap();
        assert_eq!(store.list().unwrap(), ["s0", "s1", "s2"]);
        // A second holder of the store is refused while the first lives.
        assert_eq!(Store::open(&s.store()).unwrap_err(), Refused::Locked);
    }
    std::fs::remove_dir(&dirs[2]).unwrap();
    pod_core::files::replace_private(&s.store().join("junk.session"), b"{\"version\":", 0o600, false).unwrap();
    let store = Store::open(&s.store()).unwrap();
    let adopted = store.adopt().unwrap();
    let names: Vec<&str> = adopted.restored.iter().map(|r| r.record.name.as_str()).collect();
    assert_eq!(names, ["s0", "s1", "s2"]);
    assert_eq!(adopted.restored.iter().map(|r| r.cwd_found).collect::<Vec<_>>(), [true, true, false]);
    assert_eq!(adopted.restored[0].record, {
        let mut r = full("s0", &dirs[0]);
        r.rows = 20;
        r
    });
    assert_eq!(adopted.refused.len(), 1);
    assert_eq!(adopted.refused[0], ("junk".to_owned(), Refused::CutShort));
    store.remove("s1").unwrap();
    store.remove("s1").unwrap();
    assert_eq!(store.list().unwrap(), ["junk", "s0", "s2"]);
}
