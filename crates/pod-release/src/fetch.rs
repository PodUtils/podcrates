//! One file of a release over HTTPS (feature `fetch`), through the
//! caller's `pod_proxy::Client`: its way out (a proxy), its TLS and its
//! user agent, as each connection of the consumer goes. A GET follows its
//! redirects to at most [`REDIRECTS`] hops and on HTTPS alone, and its body
//! is bounded in size and time. GitHub sends an asset to a signed URL of
//! another host; that URL carries a credential of the moment in its query,
//! so no message names more of a URL than its host and its path.
//!
//! The base is podssh's `update/fetch.rs`; its URL and its redirects are
//! the client's of `pod-proxy` now.

use std::time::Duration;

use pod_proxy::Client;
use pod_proxy::client::Request;

use crate::Error;

/// The most redirects that one file follows: GitHub's asset takes one.
pub const REDIRECTS: u8 = 5;

/// Where and how a release's files are fetched.
#[derive(Clone, Debug)]
pub struct Fetcher {
    pub client: Client,
    /// Refuse a URL that is not `https://`. Only a test against a stand-in
    /// on the loopback turns it off ([`Fetcher::allow_plain_http`]), and
    /// then only for an `http://` URL of the loopback: no setting fetches a
    /// file of another host with no TLS. The check of each certificate is
    /// the client's, and no setting of the crate turns it off.
    pub https_only: bool,
}

/// `url` with no query and no fragment: what a message may say.
pub fn shown(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

impl Fetcher {
    /// A fetcher over `client`, HTTPS only.
    pub fn new(client: Client) -> Fetcher {
        Fetcher { client, https_only: true }
    }

    /// Take `http://` URLs of the loopback too: for a stand-in.
    pub fn allow_plain_http(mut self) -> Fetcher {
        self.https_only = false;
        self
    }

    /// Refuse `url` unless it is `https://`, or `http://` of the loopback
    /// (`127.0.0.0/8`, `[::1]` or `localhost`) when plain HTTP is allowed.
    pub fn check_url(&self, url: &str) -> Result<(), Error> {
        if url.starts_with("https://") || (!self.https_only && plain_loopback(url)) {
            return Ok(());
        }
        Err(Error::Config(format!("{}: not an https:// URL", shown(url))))
    }

    /// The body of `url`, of `max` bytes at most, within `limit` for the
    /// whole of it, redirects included. A 404 is [`Error::NotFound`].
    pub async fn get(&self, url: &str, accept: &str, max: usize, limit: Duration) -> Result<Vec<u8>, Error> {
        let at = shown(url);
        self.check_url(url)?;
        let request =
            Request::new("GET", url).header("Accept", accept).redirects(REDIRECTS).max_body(max).timeout(limit);
        let answer = self.client.send(request).await.map_err(|e| Error::Unavailable(e.chain()))?;
        let last = shown(&answer.url);
        let last = if last.is_empty() { at } else { last };
        match answer.status {
            200 => Ok(answer.body),
            404 => Err(Error::NotFound(format!("{last}: not found (HTTP 404)"))),
            status => Err(Error::Unavailable(format!(
                "{last}: HTTP {status} {}: {}",
                pod_core::text::one_line(&answer.reason),
                answer.body_text(120)
            ))),
        }
    }
}

/// `url` is `http://` and its host is on the loopback.
fn plain_loopback(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // A user part (`user@host`) would hide the host from a reader.
    if authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => authority.rsplit_once(':').map_or(authority, |(h, _)| h),
    };
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The client of the tests: direct, with the provider of `ring`.
#[cfg(test)]
pub(crate) fn test_client() -> Client {
    use pod_proxy::{Dialer, ProxyChoice, Settings};
    use std::sync::Arc;
    let dialer =
        Dialer::new(Settings::new("pod-release", ProxyChoice::Direct), Arc::new(pod_proxy::resolve::System::new()));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let words = pod_tls::Words::new("pod-release");
    let context = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(words)));
    Client::new(context, Arc::new(dialer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_message_shows_holds_no_query() {
        assert_eq!(
            shown("https://release-assets.githubusercontent.com/a/b?sig=SECRET&exp=1"),
            "https://release-assets.githubusercontent.com/a/b"
        );
        assert_eq!(shown("https://github.com/o/r#x"), "https://github.com/o/r");
    }

    /// Plain HTTP reaches the loopback alone, and only when a test allows
    /// it: no setting fetches a file of another host with no TLS.
    #[test]
    fn plain_http_reaches_the_loopback_alone() {
        let plain = Fetcher::new(test_client()).allow_plain_http();
        for url in ["http://127.0.0.1:8080/a", "http://127.9.0.1/a", "http://[::1]:80/a", "http://LOCALHOST:1/a?x=1"] {
            assert!(plain.check_url(url).is_ok(), "{url}");
            assert!(matches!(Fetcher::new(test_client()).check_url(url), Err(Error::Config(_))), "{url}");
        }
        for url in [
            "http://example.com/a",
            "http://10.0.0.1/a",
            "http://127.0.0.1.example.com/a",
            "http://127.0.0.1@example.com/a",
            "http://localhost.example.com/a",
            "ftp://127.0.0.1/a",
        ] {
            let err = plain.check_url(url).unwrap_err();
            assert!(matches!(&err, Error::Config(why) if why.contains("not an https:// URL")), "{url}: {err:?}");
        }
        assert!(Fetcher::new(test_client()).check_url("https://example.com/a").is_ok());
    }
}
