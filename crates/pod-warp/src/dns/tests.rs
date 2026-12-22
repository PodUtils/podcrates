use super::ask::{self, Asked};
use super::*;

const V4: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
const V6: IpAddr = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1));

/// The cache keeps each family apart, for its TTL and at most MAX_TTL; a
/// TTL of zero and no TTL keep nothing; no address stays for its TTL.
#[tokio::test(start_paused = true)]
async fn the_cache_keeps_each_family_for_its_ttl() {
    let cache = DnsCache::new();
    cache.put("Example.COM.", wire::A, &[V4], Some(10));
    assert_eq!(cache.get("example.com", wire::A), Some(vec![V4]));
    assert_eq!(cache.get("example.com", wire::AAAA), None, "the families are apart");
    cache.put("zero.test", wire::A, &[V4], Some(0));
    cache.put("none.test", wire::A, &[V4], None);
    cache.put("empty.test", wire::A, &[], Some(30));
    assert!(cache.get("zero.test", wire::A).is_none() && cache.get("none.test", wire::A).is_none());
    assert_eq!(cache.get("empty.test", wire::A), Some(vec![]), "the cache knows: no address");
    cache.put("long.test", wire::AAAA, &[V6], Some(86_400));
    tokio::time::advance(Duration::from_secs(11)).await;
    assert_eq!(cache.get("example.com", wire::A), None, "the TTL ran out");
    assert_eq!(cache.get("long.test", wire::AAAA), Some(vec![V6]));
    tokio::time::advance(MAX_TTL).await;
    assert_eq!(cache.get("empty.test", wire::A), None, "the negative TTL ran out");
    assert_eq!(cache.get("long.test", wire::AAAA), None, "MAX_TTL bounds a long TTL");
}

/// A full cache drops an eighth of its answers for a new name, not all.
#[tokio::test(start_paused = true)]
async fn a_full_cache_keeps_most_answers() {
    let cache = DnsCache::new();
    for i in 0..MAX_CACHE_ENTRIES {
        cache.put(&format!("n{i}.test"), wire::A, &[V4], Some(60));
    }
    assert_eq!(cache.len(), MAX_CACHE_ENTRIES);
    cache.put("one-more.test", wire::A, &[V4], Some(60));
    assert!(cache.len() >= MAX_CACHE_ENTRIES - MAX_CACHE_ENTRIES / 8, "{}", cache.len());
    assert!(cache.len() <= MAX_CACHE_ENTRIES);
    assert_eq!(cache.get("one-more.test", wire::A), Some(vec![V4]));
    // A full cache drops its expired answers first.
    let cache = DnsCache::new();
    for i in 0..MAX_CACHE_ENTRIES {
        cache.put(&format!("n{i}.test"), wire::A, &[V4], Some(60));
    }
    tokio::time::advance(Duration::from_secs(61)).await;
    cache.put("after.test", wire::A, &[V4], Some(60));
    assert_eq!(cache.len(), 1);
}

/// Only the answer to the query passes: its ID, the QR bit, the opcode
/// QUERY, one question, and the question bytes with the case of the
/// letters free; NXDOMAIN comes from the status.
#[test]
fn only_the_answer_to_the_query_passes() {
    let mut query = wire::query("Example.com", wire::A).unwrap();
    query[..2].copy_from_slice(&[0x12, 0x34]);
    let mut answer = wire::query("example.COM", wire::A).unwrap();
    answer[..2].copy_from_slice(&[0x12, 0x34]);
    answer[2] |= 0x80;
    assert_eq!(ask::answers(&answer, &query), Ok(()));
    let changed = |at: usize, value: u8| {
        let mut bad = answer.clone();
        bad[at] = value;
        ask::answers(&bad, &query).is_err()
    };
    assert!(changed(1, 0x35), "another ID");
    assert!(changed(2, 0x01), "a query is no answer");
    assert!(changed(2, 0x81 | 0x10), "another opcode");
    assert!(changed(5, 2), "two questions");
    assert!(changed(13, b'x'), "another name");
    assert!(ask::answers(&answer[..11], &query).is_err(), "a cut header");
    let mut aaaa = wire::query("example.com", wire::AAAA).unwrap();
    aaaa[..2].copy_from_slice(&[0x12, 0x34]);
    aaaa[2] |= 0x80;
    assert!(ask::answers(&aaaa, &query).is_err(), "another type");
    answer[3] = (answer[3] & 0xf0) | 3;
    assert!(matches!(ask::read_answer(&answer, "example.com", wire::A), Err(Asked::NxDomain(_))));
    answer[3] &= 0xf0;
    assert!(matches!(ask::read_answer(&answer, "example.com", wire::A), Ok((ips, None)) if ips.is_empty()));
}

/// The addresses go A first, then AAAA, whatever the order of the answers.
#[test]
fn a_goes_before_aaaa() {
    assert_eq!(in_order(vec![(wire::AAAA, vec![V6]), (wire::A, vec![V4])]), vec![V4, V6]);
    assert_eq!(in_order(vec![(wire::AAAA, vec![V6])]), vec![V6]);
}

/// The behaviour of a scripted resolver for one family.
#[derive(Clone)]
enum Act {
    /// Addresses (and a TTL) after a delay in milliseconds.
    Answer(Vec<IpAddr>, Option<u32>, u64),
    NxDomain(u64),
    /// No answer before the deadline.
    Silent,
}

/// A transport that plays a script: one act for each resolver and family;
/// it keeps each question that it got.
struct Script {
    acts: Vec<(IpAddr, u16, Act)>,
    asked: std::sync::Mutex<Vec<(IpAddr, u16)>>,
}

impl Script {
    fn new(acts: Vec<(IpAddr, u16, Act)>) -> Script {
        Script { acts, asked: std::sync::Mutex::new(Vec::new()) }
    }

    fn asked(&self) -> Vec<(IpAddr, u16)> {
        self.asked.lock().unwrap().clone()
    }
}

impl Ask for Script {
    fn ask(
        &self,
        resolver: SocketAddr,
        _name: &str,
        kind: u16,
        deadline: Instant,
    ) -> impl Future<Output = Answer> + Send {
        self.asked.lock().unwrap().push((resolver.ip(), kind));
        let act = self.acts.iter().find(|(r, k, _)| *r == resolver.ip() && *k == kind).map(|(_, _, a)| a.clone());
        async move {
            match act.unwrap_or(Act::Silent) {
                Act::Answer(ips, ttl, ms) => {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    Ok((ips, ttl))
                }
                Act::NxDomain(ms) => {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    Err(Asked::NxDomain("NXDOMAIN".into()))
                }
                Act::Silent => {
                    tokio::time::sleep_until(deadline).await;
                    Err(Asked::Failed("no answer in time".into()))
                }
            }
        }
    }
}

const R1: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1));
const R2: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 0, 0, 1));
const LIMIT: Duration = Duration::from_secs(5);

fn view<'a>(script: &'a Script, v6: bool, cache: Option<&'a DnsCache>) -> View<'a, Script> {
    static RESOLVERS: [IpAddr; 2] = [R1, R2];
    View { asker: script, v4: true, v6, resolvers: &RESOLVERS, cache }
}

/// A silent resolver takes its share of the time only: the next resolver
/// answers inside the limit of the lookup. With each resolver silent, the
/// lookup fails at the limit.
#[tokio::test(start_paused = true)]
async fn a_silent_resolver_does_not_take_the_time_of_the_next() {
    let script = Script::new(vec![(R1, wire::A, Act::Silent), (R2, wire::A, Act::Answer(vec![V4], Some(60), 50))]);
    let start = Instant::now();
    let found = view(&script, false, None).resolve("a.test", LIMIT).await.unwrap();
    assert_eq!(found, vec![V4]);
    assert_eq!(script.asked(), vec![(R1, wire::A), (R2, wire::A)]);
    assert!(start.elapsed() <= LIMIT / 2 + Duration::from_millis(100), "{:?}", start.elapsed());
    let silent = Script::new(vec![]);
    let start = Instant::now();
    assert!(view(&silent, false, None).resolve("a.test", LIMIT).await.is_err());
    assert!(start.elapsed() <= LIMIT, "{:?}", start.elapsed());
    assert_eq!(silent.asked().len(), 2, "each resolver had its share");
}

/// An address of one family is the answer when the other family says
/// NXDOMAIN, in each order of the answers.
#[tokio::test(start_paused = true)]
async fn an_address_beats_nxdomain_in_each_order() {
    for (a, aaaa, want) in [
        (Act::Answer(vec![V4], Some(60), 10), Act::NxDomain(5), V4),
        (Act::Answer(vec![V4], Some(60), 5), Act::NxDomain(10), V4),
        (Act::NxDomain(5), Act::Answer(vec![V6], Some(60), 10), V6),
        (Act::NxDomain(10), Act::Answer(vec![V6], Some(60), 5), V6),
    ] {
        let script = Script::new(vec![(R1, wire::A, a), (R1, wire::AAAA, aaaa)]);
        let found = view(&script, true, None).resolve("a.test", LIMIT).await.unwrap();
        assert_eq!(found, vec![want]);
    }
    let script = Script::new(vec![(R1, wire::A, Act::NxDomain(5)), (R1, wire::AAAA, Act::NxDomain(5))]);
    let failure = view(&script, true, None).resolve("a.test", LIMIT).await.unwrap_err();
    assert_eq!(failure.class, Class::NotFound);
}

/// A family that answered is not asked again: the next resolver gets the
/// question of the other family alone.
#[tokio::test(start_paused = true)]
async fn the_next_resolver_gets_only_the_questions_with_no_answer() {
    let script = Script::new(vec![
        (R1, wire::A, Act::Answer(vec![], Some(60), 5)),
        (R1, wire::AAAA, Act::Silent),
        (R2, wire::AAAA, Act::Answer(vec![V6], Some(60), 5)),
    ]);
    let cache = DnsCache::new();
    let found = view(&script, true, Some(&cache)).resolve("a.test", LIMIT).await.unwrap();
    assert_eq!(found, vec![V6]);
    assert_eq!(script.asked(), vec![(R1, wire::A), (R1, wire::AAAA), (R2, wire::AAAA)]);
    assert_eq!(cache.get("a.test", wire::A), Some(vec![]));
    assert_eq!(cache.get("a.test", wire::AAAA), Some(vec![V6]));
}

/// The cache is the answer when it knows each family of the device: then
/// the dial has each address of each family. With one family alone, the
/// lookup asks each family again. A cache that knows no address of each
/// family is an answer too.
#[tokio::test(start_paused = true)]
async fn the_cache_answers_when_it_knows_each_family() {
    let script = Script::new(vec![
        (R1, wire::A, Act::Answer(vec![V4], Some(60), 5)),
        (R1, wire::AAAA, Act::Answer(vec![V6], Some(60), 5)),
    ]);
    let cache = DnsCache::new();
    cache.put("a.test", wire::A, &[V4], Some(60));
    let found = view(&script, true, Some(&cache)).resolve("a.test", LIMIT).await.unwrap();
    assert_eq!(found, vec![V4, V6], "one family alone: each family is asked");
    assert_eq!(script.asked(), vec![(R1, wire::A), (R1, wire::AAAA)]);
    let again = view(&script, true, Some(&cache)).resolve("a.test", LIMIT).await.unwrap();
    assert_eq!(again, vec![V4, V6]);
    assert_eq!(script.asked().len(), 2, "the cache knows each family: no question");
    let none = DnsCache::new();
    none.put("b.test", wire::A, &[], Some(60));
    none.put("b.test", wire::AAAA, &[], Some(60));
    let quiet = Script::new(vec![]);
    assert!(view(&quiet, true, Some(&none)).resolve("b.test", LIMIT).await.is_err());
    assert!(quiet.asked().is_empty());
}

/// The cache takes each answer when it comes: its TTL counts from then, a
/// slow family of the same lookup does not delay it, and an older lookup
/// does not replace the answer of a newer one. An answer with no time
/// takes the place of an older answer.
#[tokio::test(start_paused = true)]
async fn the_cache_takes_each_answer_when_it_comes() {
    let script = Script::new(vec![
        (R1, wire::A, Act::Answer(vec![], Some(1), 5)),
        (R1, wire::AAAA, Act::Silent),
        (R2, wire::AAAA, Act::Answer(vec![V6], Some(60), 5)),
    ]);
    let cache = DnsCache::new();
    let start = Instant::now();
    assert_eq!(view(&script, true, Some(&cache)).resolve("a.test", LIMIT).await.unwrap(), vec![V6]);
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    assert_eq!(cache.get("a.test", wire::A), None, "the negative TTL of 1 s counted from 5 ms");
    // An older lookup (A: no address at 5 ms, AAAA slow) and a newer one
    // (A: an address at 10 ms) share the cache: the newer answer stays.
    let older = Script::new(vec![
        (R1, wire::A, Act::Answer(vec![], Some(60), 5)),
        (R1, wire::AAAA, Act::Answer(vec![], Some(60), 500)),
    ]);
    let newer = Script::new(vec![
        (R1, wire::A, Act::Answer(vec![V4], Some(60), 10)),
        (R1, wire::AAAA, Act::Answer(vec![], Some(60), 10)),
    ]);
    let shared = DnsCache::new();
    let (older_view, newer_view) = (view(&older, true, Some(&shared)), view(&newer, true, Some(&shared)));
    let (_, second) = tokio::join!(older_view.resolve("b.test", LIMIT), newer_view.resolve("b.test", LIMIT));
    assert_eq!(second.unwrap(), vec![V4]);
    assert_eq!(shared.get("b.test", wire::A), Some(vec![V4]), "the newer answer stays");
    cache.put("c.test", wire::A, &[V4], Some(60));
    cache.put("c.test", wire::A, &[V4], Some(0));
    assert_eq!(cache.get("c.test", wire::A), None, "a TTL of zero takes the place of the older answer");
}

/// A fast answer of one family does not cut the other: both families come
/// back, and then from the cache.
#[tokio::test(start_paused = true)]
async fn a_fast_family_does_not_cut_the_other() {
    let script = Script::new(vec![
        (R1, wire::A, Act::Answer(vec![V4], Some(60), 5)),
        (R1, wire::AAAA, Act::Answer(vec![V6], Some(60), 100)),
    ]);
    let cache = DnsCache::new();
    assert_eq!(view(&script, true, Some(&cache)).resolve("a.test", LIMIT).await.unwrap(), vec![V4, V6]);
    assert_eq!(view(&script, true, Some(&cache)).resolve("a.test", LIMIT).await.unwrap(), vec![V4, V6]);
    assert_eq!(script.asked().len(), 2, "the second lookup is an answer of the cache");
}

/// With no random bytes, a question has no UDP ID: it goes over TCP alone.
#[test]
fn no_random_bytes_means_tcp_alone() {
    struct Dry;
    impl pod_core::entropy::Entropy for Dry {
        fn fill(&mut self, _: &mut [u8]) -> Result<(), pod_core::entropy::NoRandom> {
            Err(pod_core::entropy::NoRandom)
        }
    }
    assert_eq!(ask::query_id(&mut Dry), None);
    assert!(ask::query_id(&mut pod_core::entropy::OsEntropy).is_some());
}
