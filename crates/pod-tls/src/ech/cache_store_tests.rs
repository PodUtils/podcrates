//! The store behind the cache, a fake store and a clock that the tests move:
//! a hit survives a new cache, an entry past its time is not used, a miss is
//! stored with its time, a stored time too far ahead and a failure are no
//! entry, and a refused name leaves the store.

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use super::super::store::{Store, expires_at, left_until};
use super::*;

struct Hand(Arc<Mutex<Instant>>);

impl Clock for Hand {
    fn now(&self) -> Instant {
        *self.0.lock().unwrap()
    }
}

/// A store in a map, shared by the caches of a test.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<HashMap<String, (Lookup, Duration)>>>);

impl Store for Fake {
    fn load(&self, name: &str) -> Option<(Lookup, Duration)> {
        self.0.lock().unwrap().get(name).cloned()
    }
    fn save(&self, name: &str, found: &Lookup, ttl: Duration) {
        self.0.lock().unwrap().insert(name.to_string(), (found.clone(), ttl));
    }
    fn forget(&self, name: &str) {
        self.0.lock().unwrap().remove(name);
    }
}

const LIST: &[u8] = &[0x00, 0x04, 0xfe, 0x0d, 0x00, 0x00];

fn cache(store: &Fake) -> (Cache, Arc<Mutex<Instant>>) {
    let at = Arc::new(Mutex::new(Instant::now()));
    (Cache::with_clock(Box::new(Hand(at.clone()))).with_store(Box::new(store.clone())), at)
}

type Answer = Result<Option<Published>, String>;

fn read(asked: &AtomicUsize, answer: Answer) -> impl FnOnce() -> std::future::Ready<Answer> + '_ {
    move || {
        asked.fetch_add(1, SeqCst);
        std::future::ready(answer)
    }
}

fn listed(ttl: u32) -> Answer {
    Ok(Some(Published { list: LIST.to_vec(), ttl: Some(ttl) }))
}

#[tokio::test]
async fn a_hit_survives_a_new_cache() {
    let store = Fake::default();
    let asked = AtomicUsize::new(0);
    let (first, _) = cache(&store);
    first.lookup("a.example", read(&asked, listed(600))).await;
    assert_eq!(store.load("a.example"), Some((Lookup::List(LIST.to_vec()), Duration::from_secs(600))));
    let (second, _) = cache(&store);
    assert_eq!(second.lookup("a.example", read(&asked, listed(600))).await, Lookup::List(LIST.to_vec()));
    assert_eq!(asked.load(SeqCst), 1);
}

#[tokio::test]
async fn an_entry_past_its_time_is_not_used() {
    let store = Fake::default();
    let asked = AtomicUsize::new(0);
    let (first, _) = cache(&store);
    first.lookup("a.example", read(&asked, listed(600))).await;
    // The consumer drops an entry whose time ended: it loads nothing.
    store.0.lock().unwrap().get_mut("a.example").unwrap().1 = Duration::ZERO;
    let (second, _) = cache(&store);
    second.lookup("a.example", read(&asked, listed(600))).await;
    assert_eq!(asked.load(SeqCst), 2);
}

/// A loaded entry lasts for the time that the store gave, in memory too.
#[tokio::test]
async fn a_loaded_entry_ends_with_its_time_left() {
    let store = Fake::default();
    store.save("a.example", &Lookup::List(LIST.to_vec()), Duration::from_secs(60));
    let asked = AtomicUsize::new(0);
    let (cache, at) = cache(&store);
    cache.lookup("a.example", read(&asked, listed(600))).await;
    assert_eq!(asked.load(SeqCst), 0);
    *at.lock().unwrap() += Duration::from_secs(61);
    store.0.lock().unwrap().clear();
    cache.lookup("a.example", read(&asked, listed(600))).await;
    assert_eq!(asked.load(SeqCst), 1);
}

#[tokio::test]
async fn a_miss_is_stored_with_a_time_of_five_minutes() {
    let store = Fake::default();
    let asked = AtomicUsize::new(0);
    let (first, _) = cache(&store);
    first.lookup("p.example", read(&asked, Ok(None))).await;
    assert_eq!(store.load("p.example"), Some((Lookup::None(Why::NotPublished), NO_TTL)));
    let (second, _) = cache(&store);
    assert_eq!(second.lookup("p.example", read(&asked, Ok(None))).await, Lookup::None(Why::NotPublished));
    assert_eq!(asked.load(SeqCst), 1);
}

#[tokio::test]
async fn a_failed_read_is_not_stored() {
    let store = Fake::default();
    let asked = AtomicUsize::new(0);
    let (first, _) = cache(&store);
    first.lookup("f.example", read(&asked, Err("timeout".into()))).await;
    assert!(store.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_stored_time_over_the_ceiling_or_a_stored_failure_is_no_entry() {
    let store = Fake::default();
    store.save("far.example", &Lookup::List(LIST.to_vec()), CEILING + Duration::from_secs(1));
    store.save("bad.example", &Lookup::None(Why::Cooled), Duration::from_secs(60));
    let asked = AtomicUsize::new(0);
    let (cache, _) = cache(&store);
    cache.lookup("far.example", read(&asked, listed(600))).await;
    cache.lookup("bad.example", read(&asked, listed(600))).await;
    assert_eq!(asked.load(SeqCst), 2);
}

#[tokio::test]
async fn a_refused_name_leaves_the_store() {
    let store = Fake::default();
    let asked = AtomicUsize::new(0);
    let (cache, at) = cache(&store);
    cache.lookup("a.example", read(&asked, listed(600))).await;
    cache.refused("a.example");
    assert!(store.load("a.example").is_none());
    *at.lock().unwrap() += COOL + Duration::from_secs(1);
    cache.lookup("a.example", read(&asked, listed(600))).await;
    assert_eq!(asked.load(SeqCst), 2);
}

#[test]
fn the_text_form_keeps_a_list_and_a_miss_only() {
    let list = Lookup::List(LIST.to_vec());
    assert_eq!(Lookup::from_text(&list.to_text().unwrap()), Some(list));
    let miss = Lookup::None(Why::NotPublished);
    assert_eq!(Lookup::from_text(&miss.to_text().unwrap()), Some(miss));
    assert_eq!(Lookup::None(Why::Cooled).to_text(), None);
    assert_eq!(Lookup::None(Why::ReadFailed("x".into())).to_text(), None);
    assert_eq!(Lookup::from_text("list !!"), None);
    assert_eq!(Lookup::from_text("list "), None);
    assert_eq!(Lookup::from_text("other"), None);
}

#[test]
fn a_wall_clock_expiry_is_refused_past_the_ceiling_or_the_past() {
    let end = expires_at(1000, Duration::from_secs(60));
    assert_eq!(left_until(end, 1000), Some(Duration::from_secs(60)));
    assert_eq!(left_until(end, 1060), None);
    assert_eq!(left_until(end, 2000), None);
    assert_eq!(left_until(1000 + CEILING.as_secs(), 1000), Some(CEILING));
    assert_eq!(left_until(1001 + CEILING.as_secs(), 1000), None);
}

/// The cache of a shared state (a context's `Ech`) takes its store after it
/// is made: it keeps a list there and a refusal forgets it.
#[tokio::test]
async fn a_store_set_on_a_shared_state_keeps_and_forgets_a_list() {
    let store = Fake::default();
    let ech = super::super::Ech::new();
    ech.set_store(Box::new(store.clone()));
    let asked = AtomicUsize::new(0);
    ech.cache().lookup("a.example", read(&asked, listed(600))).await;
    assert_eq!(store.load("a.example"), Some((Lookup::List(LIST.to_vec()), Duration::from_secs(600))));
    ech.cache().refused("a.example");
    assert!(store.load("a.example").is_none());
}
