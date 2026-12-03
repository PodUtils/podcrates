//! A relay list for a long run: it reads the cached pool again when the pool
//! file changed, and a list that the user named stays as it is.

mod cleanup;

use std::path::PathBuf;

use pod_relay::cache::Cache;
use pod_relay::relay::{LiveList, RelayList, default_relay_host, select_relays};

/// A fresh, empty scratch directory unique to one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pod-relay-live-list-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    pod_relay::cache::private_dir(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// A pool file of a test.
enum Pool {
    /// No file: the seed of the default relay.
    Seed,
    Hosts(&'static [&'static str]),
    Raw(&'static str),
}

/// The pool file of the default host in `cache`: `hosts`, the text `raw`,
/// or no file.
fn write_pool(cache: &Cache, pool: &Pool) {
    let name = pod_relay::pool::file_name(default_relay_host());
    let body = match pool {
        Pool::Seed => {
            for dir in cache.dirs() {
                let _ = std::fs::remove_file(dir.join(&name));
            }
            return;
        }
        Pool::Hosts(hosts) => format!(r#"{{"fetched_ms":1900000000000,"hosts":{hosts:?}}}"#),
        Pool::Raw(text) => text.to_string(),
    };
    cache.store_file(&name, body.as_bytes()).unwrap();
}

/// The names of the hosts of `list`.
fn names(list: &RelayList) -> Vec<String> {
    list.hosts.iter().map(|h| h.name()).collect()
}

/// The default host and `alternates`.
fn default_and(alternates: &[&str]) -> Vec<String> {
    std::iter::once(default_relay_host()).chain(alternates.iter().copied()).map(str::to_string).collect()
}

/// One list for the run reads the pool again at the next open when the pool
/// file was written again (podnet's table). A list of the user stays as it
/// is. Rows: (the hosts that the user named, the pool at the start, the pool
/// written during the run, the hosts of the next open).
#[test]
fn a_live_list_reads_the_pool_that_changed_during_the_run() {
    // The list with no pool file: the default host and its seed.
    let seed = select_relays(None, None, &pod_relay::pool::alternates(&Cache::none(), default_relay_host())).unwrap();
    let seed: Vec<&str> = seed.hosts[1..].iter().map(|h| h.host.as_str()).collect();
    assert!(!seed.is_empty(), "the default relay has a seed");
    const A: &str = "a.ssh.relay.ajam.dev";
    const B: &str = "b.ssh.relay.ajam.dev";
    const C: &str = "c.ssh.relay.ajam.dev";
    let named = Some("https://x.example,https://y.example");
    let named_hosts = vec!["x.example".to_string(), "y.example".to_string()];
    let rows: Vec<(Option<&str>, Pool, Pool, Vec<String>)> = vec![
        (None, Pool::Seed, Pool::Hosts(&[A, B]), default_and(&[A, B])),
        (None, Pool::Hosts(&[A, B]), Pool::Hosts(&[C]), default_and(&[C])),
        (None, Pool::Hosts(&[A, B]), Pool::Hosts(&[B, A]), default_and(&[B, A])),
        (None, Pool::Hosts(&[A]), Pool::Hosts(&[A]), default_and(&[A])),
        (None, Pool::Hosts(&[A]), Pool::Seed, default_and(&seed)),
        // A host of another deployment is not taken.
        (None, Pool::Hosts(&[A]), Pool::Hosts(&["evil.example.org"]), default_and(&[])),
        // A file that does not parse is no pool: the seed.
        (None, Pool::Hosts(&[A]), Pool::Raw("{not json"), default_and(&seed)),
        (named, Pool::Seed, Pool::Hosts(&[A, B]), named_hosts.clone()),
        (named, Pool::Hosts(&[A]), Pool::Hosts(&[C]), named_hosts.clone()),
    ];
    for (n, (flag, start, during, want)) in rows.into_iter().enumerate() {
        let cache = Cache::in_dirs(vec![scratch(&format!("row{n}"))]);
        write_pool(&cache, &start);
        let list = LiveList::select(flag, None, &cache).unwrap();
        let clone = list.clone();
        let before = names(&list.current(&cache));
        assert_eq!(list.first().name(), want[0], "row {n}: the first host stays");
        write_pool(&cache, &during);
        assert_eq!(names(&list.current(&cache)), want, "row {n}: after the write (before: {before:?})");
        assert_eq!(names(&clone.current(&cache)), want, "row {n}: a clone reads the same pool");
        assert_eq!(list.first().name(), want[0], "row {n}");
        assert_eq!(list.current(&cache).explicit, flag.is_some(), "row {n}");
    }
}

/// The variable of the consumer names a list as the flag does; a list that
/// the caller gives stays as it is.
#[test]
fn a_live_list_of_the_user_stays_as_it_is() {
    let cache = Cache::in_dirs(vec![scratch("named")]);
    let list = LiveList::select(None, Some("x.example:8443".into()), &cache).unwrap();
    write_pool(&cache, &Pool::Hosts(&["a.ssh.relay.ajam.dev"]));
    assert_eq!(names(&list.current(&cache)), ["x.example:8443"]);
    assert_eq!(list.first().name(), "x.example:8443");
    let given = select_relays(Some("y.example"), None, &[]).unwrap();
    assert_eq!(LiveList::fixed(given.clone()).current(&cache), given);
    assert!(LiveList::select(Some(" , "), None, &cache).is_err(), "a list with no host is refused");
}

/// The pool is read again only when its file changed: a change of the
/// permissions alone keeps the last list, also when the cache would now
/// refuse the file.
#[cfg(unix)]
#[test]
fn a_live_list_reads_the_pool_only_when_the_file_changed() {
    use std::os::unix::fs::PermissionsExt;
    let cache = Cache::in_dirs(vec![scratch("unchanged")]);
    write_pool(&cache, &Pool::Hosts(&["a.ssh.relay.ajam.dev"]));
    let list = LiveList::select(None, None, &cache).unwrap();
    let want = default_and(&["a.ssh.relay.ajam.dev"]);
    assert_eq!(names(&list.current(&cache)), want);
    let path = cache.dirs()[0].join(pod_relay::pool::file_name(default_relay_host()));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(names(&list.current(&cache)), want, "the same file: no read");
    write_pool(&cache, &Pool::Hosts(&["b.ssh.relay.ajam.dev"]));
    assert_eq!(names(&list.current(&cache)), default_and(&["b.ssh.relay.ajam.dev"]));
}
