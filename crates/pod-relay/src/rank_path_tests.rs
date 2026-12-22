use std::sync::{Arc, Mutex};

use super::*;
use crate::rank::{self, Entry, Figures, Rank, SCHEMA};
use crate::rank_list::Sample;
use crate::rank_store::{LOCK_WAIT, Wait};

const NOW: i64 = 1_800_000_000_000;
const DAY: i64 = 24 * 3600 * 1000;
const EGRESS: &str = "0123456789abcdef";

fn sample(at_ms: i64, ms: f64) -> PathSample {
    PathSample { at_ms, ms, id: at_ms as u64, held: false }
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    pod_core::files::new_temp_dir(&std::env::temp_dir(), tag).unwrap()
}

/// Five samples of each of 129 pairs, one pair after the other: each pair
/// keeps its newest four, and the pair seen least lately goes. A sample a
/// day old or from the future goes, and a pair with none left; the fields
/// of the rank that are not paths stay as they were.
#[test]
fn path_history_is_bounded() {
    let mut paths = Paths::new();
    for p in 0..=MOST_PAIRS as i64 {
        for s in 0..5 {
            let at = NOW - DAY / 2 + p * 10 + s;
            record(&mut paths, &pair(&format!("h{p}.relay.test"), "e"), sample(at, s as f64));
        }
    }
    bound(&mut paths, NOW);
    assert_eq!(paths.len(), MOST_PAIRS);
    assert!(!paths.contains_key(&pair("h0.relay.test", "e")), "the pair seen least lately goes");
    for samples in paths.values() {
        assert_eq!(samples.iter().map(|s| s.ms).collect::<Vec<_>>(), [1.0, 2.0, 3.0, 4.0]);
    }
    // At a day after the second sample of the last pair, only it is a day
    // old; the rest of that pair stays, and each other pair goes.
    let late = NOW - DAY / 2 + MOST_PAIRS as i64 * 10 + 1 + DAY;
    let mut aged = paths.clone();
    bound(&mut aged, late);
    let left: Vec<f64> = aged.values().flatten().map(|s| s.ms).collect();
    assert_eq!(left, [2.0, 3.0, 4.0], "a sample of exactly a day goes, a younger one stays");
    let mut future = Paths::new();
    future.insert("k@e".into(), vec![sample(NOW + 1, 5.0)]);
    future.insert("j@e".into(), vec![PathSample { ms: f64::NAN, ..sample(NOW, 0.0) }]);
    bound(&mut future, NOW);
    assert!(future.is_empty(), "a sample from the future or of no time goes, and its pair");

    // Through the file: the other fields stay, and the bounds hold.
    let dir = temp_dir("pod-relay-path-bounded");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let mut kept = Rank { schema: SCHEMA, egress: "e".into(), background_ms: 42, ..Rank::default() };
    kept.by_target.insert("github.com:22".into(), Entry { made_ms: NOW, ..Entry::default() });
    kept.samples.insert("a.relay.test".into(), vec![Sample { at_ms: NOW, egress: "e".into(), open_ms: 300.0 }]);
    let now = crate::pool::now_ms();
    // An oversized history as an older writer could leave it.
    let mut big = kept.clone();
    big.paths.insert("k@e".into(), (0..40).map(|i| sample(now - i, i as f64)).collect());
    for i in 0..300 {
        big.paths.insert(format!("{i:016x}@e"), vec![sample(now - 1000 - i, 5.0)]);
    }
    rank::save(&cache, &big).unwrap();
    crate::rank_store::update(&cache, Wait::Up(LOCK_WAIT), |_| {}).unwrap();
    let read = rank::load(&cache).unwrap();
    assert_eq!(read.paths.len(), MOST_PAIRS, "the write bounds the pairs");
    assert_eq!(read.paths["k@e"].iter().map(|s| s.ms).collect::<Vec<_>>(), [3.0, 2.0, 1.0, 0.0], "the newest four");
    assert_eq!(Rank { paths: Paths::new(), ..read }, kept, "the fields that are not paths stay");
    let _ = std::fs::remove_dir_all(dir);
}

/// The rank of podnet v0.4.0-beta.27 (pod-relay before `paths`), field by
/// field, as its reader and its writer see the file.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Beta27Rank {
    schema: u32,
    egress: String,
    by_target: BTreeMap<String, Entry>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    samples: BTreeMap<String, Vec<Sample>>,
    background_ms: i64,
}

/// A file of the new code reads in beta.27 with each field of its own and
/// the schema; beta.27 writes it again with no paths, and the new code reads
/// that with no paths. A file of beta.27 reads in the new code. (A mirror
/// of the struct: the run of the binary of beta.27 is a gate of its own.)
#[test]
fn beta27_rank_round_trip() {
    let mut new = Rank { schema: SCHEMA, egress: EGRESS.into(), background_ms: 9, ..Rank::default() };
    let figures = Figures { host: "a.relay.test:443".into(), tries: 3, opened: 3, ..Figures::default() };
    new.by_target.insert("github.com:22".into(), Entry { made_ms: NOW, hosts: vec![figures], ..Entry::default() });
    new.samples.insert("a.relay.test".into(), vec![Sample { at_ms: NOW, egress: "e".into(), open_ms: 300.0 }]);
    record(&mut new.paths, &pair("a.relay.test", EGRESS), sample(NOW, 20.0));
    let text = serde_json::to_string(&new).unwrap();
    assert!(text.contains("\"paths\""), "{text}");

    let old: Beta27Rank = serde_json::from_str(&text).expect("beta.27 reads the new file");
    assert_eq!(old.schema, SCHEMA);
    assert_eq!((old.egress.as_str(), old.background_ms), (new.egress.as_str(), new.background_ms));
    assert_eq!((&old.by_target, &old.samples), (&new.by_target, &new.samples));
    let rewritten = serde_json::to_string_pretty(&old).unwrap();
    let again: Rank = serde_json::from_str(&rewritten).expect("the new code reads the file of beta.27");
    assert!(again.paths.is_empty(), "beta.27 drops the paths: a cold cache");
    assert_eq!(Rank { paths: Paths::new(), ..new.clone() }, again);

    let dir = temp_dir("pod-relay-path-beta27");
    crate::cache::store_file_in_first(std::slice::from_ref(&dir), rank::FILE, rewritten.as_bytes()).unwrap();
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let read = rank::load(&cache).expect("an old file reads");
    assert!(read.paths.is_empty());
    assert_eq!(read.samples, new.samples);
    let _ = std::fs::remove_dir_all(dir);
}

/// The lines of the tracing events of a test.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl tracing::field::Visit for Lines {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.lock().unwrap().push(format!("{}={value:?}", field.name()));
    }
}

impl tracing::Subscriber for Lines {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        span.record(&mut self.clone());
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        values.record(&mut self.clone());
    }
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut self.clone());
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// The credential of a proxy, the secret of a signed credential of the
/// relay and the name of a tailnet are in no file of the cache (kept, and
/// the bytes of the temporary file of the write), and in no line of the
/// log, while the samples are in the file: a data path names neither host
/// nor proxy, and its file is private.
#[test]
fn rank_redacts_credentials() {
    const USERINFO: &str = "p4ssw0rd-of-the-proxy";
    const SIGNED: &str = "SIGNEDrelaycredential0123456789";
    const TAILNET: &str = "tail9f3c2.ts.net";
    let dir = temp_dir("pod-relay-path-redacts");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let url = format!("http://user:{USERINFO}@proxy.{TAILNET}:3128");
    assert!(pod_proxy::Proxy::parse(&url).is_ok(), "the proxy of the test parses");
    let proxy_of: crate::context::ProxyOf = Arc::new(move |_: &str| pod_proxy::Proxy::parse(&url).ok());
    let settings = crate::settings::Settings { token: Some(SIGNED.into()), adaptive_order: true, ..Default::default() };
    let ctx = crate::context::Context::new(crate::testing::way(), cache.clone())
        .with_settings(settings)
        .with_proxy_of(proxy_of)
        .with_fixed_proxy(Some(443));
    let lines = Lines::default();
    let mut notes = Vec::new();
    let relay = |h: &str| crate::relay::Relay { host: h.into(), port: 443 };
    let staged = tracing::subscriber::with_default(lines.clone(), || {
        let egress = crate::rank_list::egress_for(&ctx, "mw.relay.test");
        let note = |h: &str| PathNote::of_open(&cache, h, Some(&egress)).unwrap();
        assert!(note("mw.relay.test").credit(Duration::from_millis(300), crate::pool::now_ms()).unwrap().confirm());
        let staged = crate::rank_store::faults::STAGED.with(|s| s.borrow_mut().take()).expect("the staged bytes");
        assert!(note("near.relay.test").credit(Duration::from_millis(20), crate::pool::now_ms()).unwrap().confirm());
        let list =
            crate::relay::RelayList { hosts: vec![relay("mw.relay.test"), relay("near.relay.test")], explicit: false };
        let mut say = |n: &str| notes.push(n.to_string());
        let order = crate::rank_list::run_order(&ctx, &list, &list, "github.com:22", &Default::default(), &mut say);
        assert_eq!(order[0].host, "near.relay.test");
        staged
    });
    let kept = rank::load(&cache).unwrap();
    assert_eq!(kept.paths.len(), 2, "the samples are in the file");
    let mut seen: Vec<String> = lines.0.lock().unwrap().clone();
    seen.extend(notes);
    seen.push(String::from_utf8(staged).expect("the staged bytes are text"));
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).expect("each file of the cache reads");
        #[cfg(unix)]
        if path.ends_with(rank::FILE) {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        seen.push(format!("{}: {text}", path.display()));
    }
    assert!(seen.iter().any(|l| l.contains("near.relay.test")), "{seen:?}");
    let paths = serde_json::to_string(&kept.paths).unwrap();
    assert!(!paths.contains("relay.test") && !paths.contains("proxy"), "the data paths name a host: {paths}");
    for secret in [USERINFO, SIGNED, TAILNET] {
        assert!(!seen.iter().any(|l| l.contains(secret)), "{secret} in {seen:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A pair's key names no host; one host on two egresses is two pairs; no
/// proxy gives no note.
#[test]
fn a_pair_is_a_digest_and_no_proxy_gives_no_note() {
    let key = pair("Near.Relay.Test", "e");
    assert_eq!(key, pair("near.relay.test", "e"));
    assert!(!key.contains("near") && key.ends_with("@e"), "{key}");
    assert_ne!(pair("near.relay.test", "e"), pair("near.relay.test", "f"));
    let cache = Cache::none();
    assert!(PathNote::of_open(&cache, "near.relay.test", Some(rank::DIRECT)).is_none(), "no proxy");
    assert!(PathNote::of_open(&cache, "near.relay.test", None).is_none(), "no egress that the open proved");
    assert!(PathNote::of_open(&cache, "near.relay.test", Some("proxy.example:3128")).is_none(), "not a digest");
    assert!(PathNote::of_open(&cache, "near.relay.test", Some("0123456789ABCDEF")).is_none(), "upper case");
    assert!(PathNote::of_open(&cache, "near.relay.test", Some(EGRESS)).is_some());
}

/// A withdrawal takes the sample of its own session alone, once; a pair
/// keeps its newest four by the time of each, whatever the order of the
/// writes.
#[test]
fn a_withdrawal_takes_its_own_sample_alone() {
    let mut paths = Paths::new();
    record(&mut paths, "k@e", PathSample { at_ms: NOW, ms: 20.0, id: 1, held: false });
    record(&mut paths, "k@e", PathSample { at_ms: NOW - 5, ms: 30.0, id: 2, held: false });
    assert_eq!(paths["k@e"].iter().map(|s| s.id).collect::<Vec<_>>(), [2, 1], "by the time of each");
    assert!(withdraw(&mut paths, "k@e", 1));
    assert!(!withdraw(&mut paths, "k@e", 1), "once");
    assert_eq!(paths["k@e"].iter().map(|s| s.id).collect::<Vec<_>>(), [2]);
    assert!(withdraw(&mut paths, "k@e", 2) && paths.is_empty(), "an empty pair goes");
}
