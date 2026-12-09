//! Whom `podrelay serve` mints for (`--mint`, podssh's flag and words):
//! anyone, nobody, the keys of a list of a file, or the keys of a list that
//! an `https://` URL serves. The list of a URL is fetched by the daemon's
//! way out (`super::way`: the host's proxy, the trust of `--ca-file`), 1 MiB
//! at most, within 20 s, through three redirects to `https://` alone: once before the daemon takes a connection, which
//! stops the start (78) when it fails, then again each `--list-ttl SECS`
//! (300); a copy older than that and `--list-stale SECS` (3600) lets no key
//! mint (`pod_relay_serve::ssh::keys::list`). The URL's path and query may
//! hold a secret of its server: a line names its host alone.

use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_identity::allow::{Allowlist, bad_lines_said};
use pod_relay_serve::ssh::Mint;
use pod_relay_serve::ssh::keys::List;
use pod_relay_serve::ssh::keys::list::{self, Fetch, Fetched, Fetching};

use super::way::Way;

/// The words of `--mint`, as a refusal names them.
pub const WORDS: &str = "anyone, nobody, keys:FILE or keys:https://URL";
/// The largest list fetched.
pub const LIST_MOST: usize = 1 << 20;
/// Bound on a fetch, its TLS and its answer.
const FETCH_WAIT: Duration = Duration::from_secs(20);
/// The redirects followed, each to another `https://` URL.
const REDIRECTS: u8 = 3;

fn usage(why: String) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why)
}

fn config(why: String) -> Failure {
    Failure::new(Stage::Host, Class::Config, why)
}

/// How a list of a URL is read: fetched each TTL, its copy read for its
/// stale window past it while its server fails.
#[derive(Debug, Clone, Copy)]
pub struct Lists {
    pub ttl: Duration,
    pub stale: Duration,
}

impl Lists {
    /// `--list-ttl` and `--list-stale` in seconds; either one with no list
    /// of a URL is a usage error (64).
    pub fn of(word: &str, ttl: Option<u64>, stale: Option<u64>) -> Result<Lists, Failure> {
        if (ttl.is_some() || stale.is_some()) && !named(word) {
            let why = "--list-ttl and --list-stale go with --mint keys:https://..., a list of a URL";
            return Err(usage(why.to_string()));
        }
        Ok(Lists {
            ttl: ttl.map_or(list::TTL, Duration::from_secs),
            stale: stale.map_or(list::STALE, Duration::from_secs),
        })
    }
}

/// Whether `--mint WORD` names a list of a URL.
pub fn named(word: &str) -> bool {
    word.to_ascii_lowercase().starts_with("keys:https://")
}

/// Who `--mint WORD` mints for; a list of a URL is fetched by `way`.
pub fn mint_of(word: &str, lists: Lists, way: &Way) -> Result<Mint, Failure> {
    match word {
        "anyone" => Ok(Mint::Anyone),
        "nobody" | "none" => Ok(Mint::Nobody),
        _ => match word.strip_prefix("keys:").filter(|rest| !rest.is_empty()) {
            Some(rest) => Ok(Mint::Keys(list_of(rest, lists, way)?)),
            None => Err(usage(format!("--mint {word:?}: {WORDS}"))),
        },
    }
}

/// The list of `rest`, the words after `keys:`: the copy of an `https://`
/// URL's; an `http://` URL is refused (64), as its list would come in
/// cleartext and a hop could add a key; any other rest is a file.
fn list_of(rest: &str, lists: Lists, way: &Way) -> Result<List, Failure> {
    let scheme = rest.get(..8).unwrap_or(rest).to_ascii_lowercase();
    if scheme.starts_with("http://") {
        let why = "--mint keys: a list of keys is fetched over TLS alone: give its https:// URL";
        return Err(usage(why.to_string()));
    }
    if scheme != "https://" {
        return Ok(List::File(rest.into()));
    }
    let shown = shown(rest).map_err(|why| usage(format!("--mint keys: {why}")))?;
    let from = Https { client: way.client.clone(), trust: way.trust.clone(), url: rest.to_string(), shown };
    Ok(List::Fetched(Arc::new(Fetched::new(Box::new(from), lists.ttl, lists.stale))))
}

/// `https://HOST/...`: the host of a list's URL alone, with its port.
fn shown(url: &str) -> Result<String, String> {
    let rest = url.get(8..).ok_or("the URL is https://HOST/PATH")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() {
        return Err("the URL has no host".into());
    }
    if authority.contains('@') {
        return Err("the URL takes no user and no password".into());
    }
    if url.bytes().any(|b| b <= b' ' || b >= 0x7f) {
        return Err("the URL holds a space, a control character or a byte past ASCII; write it %XX".into());
    }
    Ok(format!("https://{}/...", authority.strip_suffix(":443").unwrap_or(authority)))
}

/// A list's server, by the daemon's HTTPS client and its trust.
struct Https {
    client: pod_proxy::Client,
    trust: pod_tls::Trust,
    /// The whole URL: it may hold a secret of its server's, so no line says
    /// it.
    url: String,
    shown: String,
}

impl Fetch for Https {
    fn fetch(&self) -> Fetching<'_> {
        Box::pin(async move {
            let request = pod_proxy::client::Request::new("GET", self.url.clone())
                .timeout(FETCH_WAIT)
                .trust(self.trust.clone())
                .max_body(LIST_MOST)
                .redirects(REDIRECTS);
            // The words of a failure can hold the URL: its host alone stays.
            let answer = self.client.send(request).await.map_err(|e| e.chain().replace(&self.url, &self.shown))?;
            match answer.status {
                200 => Ok(answer.body),
                status => Err(format!("HTTP {status} {}", answer.reason)),
            }
        })
    }

    fn shown(&self) -> String {
        self.shown.clone()
    }
}

/// Whom `mint` mints for, in the words of the first line. A list of a file
/// is read now, so that one that cannot be read stops the start (78); a
/// list of a URL is fetched now, and again each TTL in the runtime of the
/// caller, each line of it to `say`.
pub async fn first(mint: &Mint, say: list::Say) -> Result<String, Failure> {
    Ok(match mint {
        Mint::Anyone => "anyone".to_string(),
        Mint::Nobody => "no one".to_string(),
        Mint::Keys(List::File(file)) => {
            let list = Allowlist::read(file).map_err(config)?;
            format!("{} of {}{}", keys(&list), file.display(), bad(&list))
        }
        Mint::Keys(List::Fetched(copy)) => {
            let list = copy.refresh().await.map_err(|why| config(format!("--mint keys:{}: {why}", copy.shown())))?;
            copy.start(Some(say));
            let (ttl, stale) = (copy.ttl().as_secs(), copy.stale().as_secs());
            let read = format!("fetched again each {ttl} s, and read {stale} s more while its server fails");
            format!("the keys of the list at {} ({} now{}; {read})", copy.shown(), list::count(list.len()), bad(&list))
        }
        Mint::Net(..) => "the members of a net".to_string(),
    })
}

/// The keys of a list, in the words of the first line.
fn keys(list: &Allowlist) -> String {
    match list.len() {
        1 => "the one key".to_string(),
        n => format!("the {n} keys"),
    }
}

/// The lines of a list that hold no key, which let nobody in.
fn bad(list: &Allowlist) -> String {
    match list.bad_lines() {
        [] => String::new(),
        lines => format!("; {}, and let nobody in", bad_lines_said(lines)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists() -> Lists {
        Lists { ttl: list::TTL, stale: list::STALE }
    }

    fn way() -> Way {
        let provider = Arc::new(pod_tls::crypto::ring_hybrid());
        Way::of(&super::super::way::Vars::default(), None, provider).unwrap()
    }

    #[test]
    fn the_words_of_mint_are_anyone_nobody_and_a_list_of_a_file_or_of_an_https_url() {
        let way = way();
        assert!(matches!(mint_of("anyone", lists(), &way), Ok(Mint::Anyone)));
        assert!(matches!(mint_of("nobody", lists(), &way), Ok(Mint::Nobody)));
        assert!(matches!(mint_of("keys:/etc/podrelay/allow", lists(), &way), Ok(Mint::Keys(List::File(_)))));
        let url = mint_of("keys:https://keys.test:8443/list?secret=1", lists(), &way).unwrap();
        let Mint::Keys(List::Fetched(copy)) = url else { panic!("{url:?}") };
        assert_eq!(copy.shown(), "https://keys.test:8443/...", "the host alone");
        let at_443 = mint_of("keys:https://keys.test:443/a", lists(), &way).unwrap();
        assert_eq!(format!("{at_443:?}"), "Keys(Fetched(\"https://keys.test/...\"))");
        for (word, why) in [
            ("keys:http://keys.test/a", "over TLS alone"),
            ("keys:", "--mint \"keys:\": anyone, nobody"),
            ("net", "--mint \"net\": anyone, nobody"),
            ("keys:https://user:pw@keys.test/a", "no user and no password"),
            ("keys:https:///a", "no host"),
        ] {
            let failed = mint_of(word, lists(), &way).unwrap_err();
            assert!(failed.class == Class::Usage && failed.to_string().contains(why), "{word}: {failed}");
        }
        let failed = Lists::of("keys:/etc/allow", Some(60), None).unwrap_err();
        assert!(failed.to_string().contains("go with --mint keys:https://"), "{failed}");
        assert_eq!(Lists::of("keys:https://keys.test/a", Some(60), None).unwrap().ttl, Duration::from_secs(60));
    }
}
