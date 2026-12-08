//! The relay-token cache, in temporary directories: what it reuses, what it
//! ignores, and where it falls back to. The places of the cache and their
//! files are pod-core's, with their tests (`crates/pod-core/tests/files.rs`).

mod cleanup;

use std::path::PathBuf;

use pod_relay::cache::{
    Cache, MIN_REMAINING_MS, file_name, key_of, load_from, peek_all_from, remove_from, store_in_first, valid_token,
};
use pod_relay::relay::{default_relay_host, parse_relay};
use pod_relay::token::{relay_name, token_key, usable};

const NOW: i64 = 1_900_000_000_000;
const TOKEN: &str = "ephm1.1900000000000.forward.TESTONLYNOTACREDENTIAL";

/// A fresh, empty scratch directory unique to one test.
fn scratch(name: &str) -> PathBuf {
    cleanup::private_scratch("podssh-token-cache", name)
}

#[test]
fn a_stored_token_is_loaded_back_while_it_has_time_left() {
    let dir = scratch("roundtrip").join("cache");
    let path =
        store_in_first(std::slice::from_ref(&dir), "relay.example", TOKEN, NOW + MIN_REMAINING_MS + 1, "relay.example")
            .unwrap();
    assert_eq!(path, dir.join(file_name("relay.example")));
    let cached = load_from(std::slice::from_ref(&dir), "relay.example", NOW).expect("a cached token");
    assert_eq!(cached.token, TOKEN);
    assert!(!format!("{cached:?}").contains(TOKEN), "Debug must not show the token");

    // Another relay has its own entry.
    assert!(load_from(&[dir], "other.example", NOW).is_none());
}

#[test]
fn a_token_close_to_expiry_is_not_reused() {
    let dir = scratch("expiry");
    store_in_first(std::slice::from_ref(&dir), "relay.example", TOKEN, NOW + MIN_REMAINING_MS - 1, "relay.example")
        .unwrap();
    assert!(load_from(&[dir], "relay.example", NOW).is_none());
}

#[test]
fn the_first_usable_directory_wins_and_unusable_ones_are_skipped() {
    let root = scratch("fallback");
    // A plain file where a directory should be: nothing can be created under it.
    let blocked = root.join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let usable = root.join("usable");
    let path = store_in_first(
        &[blocked.join("sub"), usable.clone()],
        "relay.example",
        TOKEN,
        NOW + MIN_REMAINING_MS * 2,
        "relay.example",
    )
    .unwrap();
    assert!(path.starts_with(&usable), "{}", path.display());
    assert!(load_from(&[blocked.join("sub"), usable], "relay.example", NOW).is_some());
}

#[test]
fn when_no_directory_works_the_error_names_each_one() {
    let root = scratch("nowhere");
    let blocked = root.join("blocked");
    std::fs::write(&blocked, b"file").unwrap();
    let err = store_in_first(&[blocked.join("a")], "relay.example", TOKEN, NOW + MIN_REMAINING_MS * 2, "relay.example")
        .unwrap_err();
    assert!(err.contains("blocked"), "{err}");
    assert!(!err.contains(TOKEN), "the error must not contain the token");
}

#[test]
fn remove_forgets_the_token() {
    let dir = scratch("remove");
    store_in_first(std::slice::from_ref(&dir), "relay.example", TOKEN, NOW + MIN_REMAINING_MS * 2, "relay.example")
        .unwrap();
    remove_from(std::slice::from_ref(&dir), "relay.example");
    assert!(load_from(&[dir], "relay.example", NOW).is_none());
}

#[test]
fn garbage_in_the_cache_is_ignored() {
    let dir = scratch("garbage");
    std::fs::write(dir.join(file_name("relay.example")), b"{not json").unwrap();
    assert!(load_from(std::slice::from_ref(&dir), "relay.example", NOW).is_none());
    std::fs::write(dir.join(file_name("relay.example")), br#"{"token":"has space","expires":9999999999999}"#).unwrap();
    assert!(load_from(&[dir], "relay.example", NOW).is_none(), "a malformed token is not reused");
}

#[test]
fn only_header_safe_strings_count_as_tokens() {
    assert!(valid_token(TOKEN));
    for bad in ["", "short", "has space in it", "line\r\nbreak!!", &"x".repeat(5000)] {
        assert!(!valid_token(bad), "{bad:?}");
    }
    assert!(store_in_first(&[scratch("refuse")], "relay.example", "not a token", NOW, "relay.example").is_err());
}

#[test]
fn cache_file_names_cannot_escape_the_directory() {
    assert_eq!(file_name("Relay.Example"), "relay-token-relay.example.json");
    assert_eq!(file_name("../../etc/passwd"), "relay-token-.._2f.._2fetc_2fpasswd.json");
}

#[cfg(unix)]
#[test]
fn files_others_could_read_or_symlinks_are_not_trusted() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("unix-perms");
    let path =
        store_in_first(std::slice::from_ref(&dir), "relay.example", TOKEN, NOW + MIN_REMAINING_MS * 2, "relay.example")
            .unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);

    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(load_from(std::slice::from_ref(&dir), "relay.example", NOW).is_none(), "a world-readable file is ignored");

    let other = scratch("unix-link");
    let real = store_in_first(
        std::slice::from_ref(&other),
        "relay.example",
        TOKEN,
        NOW + MIN_REMAINING_MS * 2,
        "relay.example",
    )
    .unwrap();
    let linked_dir = scratch("unix-linked");
    std::os::unix::fs::symlink(&real, linked_dir.join(file_name("relay.example"))).unwrap();
    assert!(load_from(&[linked_dir], "relay.example", NOW).is_none(), "a symlink is ignored");
}

/// One token for each relay deployment: the hosts of the default deployment
/// share the default host's key, and any other host has its own (PodUtils/podssh#3).
#[test]
fn token_key_is_one_for_each_deployment() {
    let key = |r: &str| token_key(&parse_relay(r).unwrap());
    assert_eq!(key(default_relay_host()), default_relay_host());
    assert_eq!(key("tcp-eu-west-3.ssh.relay.ajam.dev"), default_relay_host());
    assert_eq!(key("TCP-EU-WEST-3.ssh.relay.ajam.dev"), default_relay_host());
    assert_eq!(key("tcp.ssh.relay.ajam.dev:8443"), default_relay_host());
    assert_eq!(key("other.example"), "other.example");
    assert_eq!(key("other.example:8443"), "other.example:8443");
    for foreign in ["relay.ajam.dev", "evil.relay.ajam.dev", "x.ssh.relay.ajam.dev.attacker.example", "dead.invalid"] {
        assert_eq!(key(foreign), foreign, "{foreign} is not of the default deployment");
    }
}

/// A cached token goes only to the deployment that minted it; an entry that
/// does not name its minting relay is not used.
#[test]
fn a_token_is_usable_only_under_the_key_of_the_relay_that_minted_it() {
    assert!(usable(default_relay_host(), Some("tcp-eu-west-3.ssh.relay.ajam.dev")));
    assert!(usable(default_relay_host(), Some(default_relay_host())));
    assert!(usable("other.example", Some("other.example")));
    assert!(usable("other.example:8443", Some("other.example:8443")));
    assert!(!usable(default_relay_host(), Some("other.example")));
    assert!(!usable("other.example", Some(default_relay_host())));
    assert!(!usable("other.example", Some("other.example:8443")));
    assert!(!usable(default_relay_host(), None), "an old entry is not used, also under the default key");
    assert!(!usable(default_relay_host(), Some("not a host")));
}

#[test]
fn an_old_entry_with_no_minting_relay_loads_but_is_not_usable() {
    let dir = scratch("old-entry");
    let old = format!(r#"{{"token":"{TOKEN}","expires":{}}}"#, NOW + MIN_REMAINING_MS * 2);
    std::fs::write(dir.join(file_name(default_relay_host())), old).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join(file_name(default_relay_host())), std::fs::Permissions::from_mode(0o600))
            .unwrap();
    }
    let cached = load_from(&[dir], default_relay_host(), NOW).expect("the old entry parses");
    assert_eq!(cached.minted_by, None);
    assert!(!usable(default_relay_host(), cached.minted_by.as_deref()));
}

/// An entry of an earlier binary has the key `minted_at`; an entry that is
/// written has the key `minted_by` and no other (T-3058).
#[test]
fn an_entry_with_the_old_key_reads_and_a_written_entry_has_the_new_key() {
    let dir = scratch("minted-key");
    let name = dir.join(file_name(default_relay_host()));
    let old = format!(
        r#"{{"token":"{TOKEN}","expires":{},"minted_at":"{}"}}"#,
        NOW + MIN_REMAINING_MS * 2,
        default_relay_host()
    );
    std::fs::write(&name, old).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&name, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let cached = load_from(std::slice::from_ref(&dir), default_relay_host(), NOW).expect("the old key reads");
    assert_eq!(cached.minted_by.as_deref(), Some(default_relay_host()));
    let peeked = peek_all_from(std::slice::from_ref(&dir));
    assert_eq!(peeked[0].1.minted_by.as_deref(), Some(default_relay_host()));
    std::fs::remove_file(&name).unwrap();
    let path = store_in_first(std::slice::from_ref(&dir), "relay.example", TOKEN, NOW + 1, "relay.example").unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("\"minted_by\"") && !text.contains("minted_at"), "{text}");
}

/// PodUtils/podssh#3: with `dead.invalid,tcp.ssh.relay.ajam.dev`, the second host
/// mints; the token is filed for its deployment, never under the first host.
#[test]
fn a_failover_files_the_token_under_the_host_that_minted_it() {
    let dir = scratch("failover");
    let (dead, live) = (parse_relay("dead.invalid").unwrap(), parse_relay(default_relay_host()).unwrap());
    let path = store_in_first(
        std::slice::from_ref(&dir),
        &token_key(&live),
        TOKEN,
        NOW + MIN_REMAINING_MS * 2,
        &relay_name(&live),
    )
    .unwrap();
    assert!(path.ends_with(file_name(default_relay_host())), "{}", path.display());
    assert!(
        load_from(std::slice::from_ref(&dir), &token_key(&dead), NOW).is_none(),
        "nothing is filed under the dead host"
    );
    let cached = load_from(&[dir], &token_key(&live), NOW).unwrap();
    assert_eq!(cached.minted_by.as_deref(), Some(default_relay_host()));
    assert!(usable(&token_key(&live), cached.minted_by.as_deref()));
}

/// Each key goes back from its file name: an escaped byte, a `_` of the key
/// too, comes back as it was; a name that `file_name` never writes is no key.
#[test]
fn peek_all_keys_round_trip_through_their_file_names() {
    for key in ["relay.example", "other.example:8443", "[::1]:8443", "__1", "::1", "a_5f", "x%y z/\\", "\u{e9}t\u{e9}"]
    {
        assert_eq!(key_of(&file_name(key)).as_deref(), Some(key), "{key:?}");
    }
    assert_eq!(key_of(&file_name("Relay.Example")).as_deref(), Some("relay.example"), "a key in lower case");
    for name in [
        "relay-token-.json",
        "relay-token-_5F.json",
        "relay-token-_2.json",
        "relay-token-_zz.json",
        "relay-token-_61.json",
        "relay-token-A.json",
        "relay-token-_ff.json",
        "relay-pool-relay.example.json",
        "relay-token-relay.example.json.tmp",
    ] {
        assert_eq!(key_of(name), None, "{name:?}");
    }
}

/// `peek_all` gives each cached key with its expiry and its minting relay,
/// and never the token: a status can list a token that another relay list
/// minted.
#[test]
fn peek_all_lists_each_key_with_no_token() {
    let dir = scratch("peek-all");
    let keys = ["relay.example", "other.example:8443", "[::1]:8443", "__1", "::1"];
    for (n, key) in (0i64..).zip(keys) {
        store_in_first(std::slice::from_ref(&dir), key, TOKEN, NOW + n, key).unwrap();
    }
    let all = peek_all_from(std::slice::from_ref(&dir));
    let mut want: Vec<&str> = keys.to_vec();
    want.sort_by_key(|k| file_name(k));
    assert_eq!(all.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), want);
    for (key, peek) in &all {
        let n = (0i64..).zip(keys).find(|(_, k)| k == key).unwrap().0;
        assert_eq!(peek.expires_ms, NOW + n, "{key}");
        assert_eq!(peek.minted_by.as_deref(), Some(key.as_str()));
        assert_eq!(peek.path, dir.join(file_name(key)));
    }
    assert!(!format!("{all:?}").contains(TOKEN), "the listing holds no token");
    assert_eq!(Cache::in_dirs(vec![dir]).peek_all(), all);
    assert!(Cache::none().peek_all().is_empty());
}

/// A file that the cache would not read is not listed: one that does not
/// parse, one with a name that `file_name` never writes, one that others
/// can read.
#[test]
fn peek_all_passes_over_a_refused_file() {
    let dir = scratch("peek-all-refused");
    store_in_first(std::slice::from_ref(&dir), "good.example", TOKEN, NOW, "good.example").unwrap();
    let open = store_in_first(std::slice::from_ref(&dir), "open.example", TOKEN, NOW, "open.example").unwrap();
    let odd = dir.join("relay-token-_zz.json");
    std::fs::copy(&open, &odd).unwrap();
    let garbage = store_in_first(std::slice::from_ref(&dir), "garbage.example", TOKEN, NOW, "garbage.example").unwrap();
    std::fs::write(&garbage, b"{not json").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&odd, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    #[cfg(not(unix))]
    std::fs::remove_file(&open).unwrap();
    let keys: Vec<String> = peek_all_from(&[dir]).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["good.example"]);
}

/// The first directory wins for a key, as `peek` reads it; the keys of the
/// first directory come first, and a key comes once.
#[test]
fn peek_all_takes_the_first_directory_first() {
    let root = scratch("peek-all-dirs");
    let (first, second) = (root.join("first"), root.join("second"));
    store_in_first(std::slice::from_ref(&first), "z.example", TOKEN, NOW + 1, "z.example").unwrap();
    store_in_first(std::slice::from_ref(&second), "z.example", TOKEN, NOW + 2, "z.example").unwrap();
    store_in_first(std::slice::from_ref(&second), "a.example", TOKEN, NOW + 3, "a.example").unwrap();
    let all = peek_all_from(&[first.clone(), second.clone()]);
    let got: Vec<(&str, i64)> = all.iter().map(|(k, p)| (k.as_str(), p.expires_ms)).collect();
    assert_eq!(got, [("z.example", NOW + 1), ("a.example", NOW + 3)]);
    assert!(all[0].1.path.starts_with(&first) && all[1].1.path.starts_with(&second));
}
