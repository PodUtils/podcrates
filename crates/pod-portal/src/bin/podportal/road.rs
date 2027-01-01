//! The way of `podportal node` and `podportal connect` to a relay: the pair, the
//! proxy of the environment, the trust, and the words of a failure. No line
//! names the relay, the proxy or a token.

use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_proxy::env::{Environment, Given as Setting, NO_PROXY_VARS_UPPER_FIRST, Rules};
use pod_proxy::{Dialer, ProxyChoice, ProxyKind, resolve};
use pod_relay::Context;
use pod_relay::cache::Cache;
use pod_ws::{Trust, Way};
use zeroize::Zeroizing;

/// The variable that holds the pair.
pub const PAIR_VARIABLE: &str = "PODPORTAL_PAIR";
/// The variables of the proxy, the first one that is set.
const PROXIES: [&str; 4] = ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"];
/// The variable of the certificates that the program trusts.
const ROOTS: &str = "SSL_CERT_FILE";
/// The most bytes of a pair.
const PAIR_MOST: u64 = 64 << 10;
/// The bound on one connection to the relay.
pub const CONNECT: Duration = Duration::from_secs(20);

/// The flags of the way.
#[derive(clap::Args, Debug, Clone)]
pub struct WayFlags {
    /// Trust only the CA certificates of this PEM file, for the relay and for an
    /// https:// proxy. The default is the file of SSL_CERT_FILE, else the
    /// certificates of the system.
    #[arg(long, value_name = "FILE")]
    pub ca_file: Option<PathBuf>,
    /// Send the password of an http:// proxy, which each host on the way to the
    /// proxy can read. Without this flag, such a proxy is refused.
    #[arg(long)]
    pub allow_cleartext_proxy_password: bool,
}

pub fn config(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Config, why)
}

/// The text of the pair: of `file`, of the standard input for `-` where the
/// command permits it, or of the variable.
pub fn pair(file: Option<&Path>, given: Option<Zeroizing<String>>, stdin: bool) -> Result<Zeroizing<String>, Failure> {
    let usage = |why: &str| Failure::new(Stage::Host, Class::Usage, why);
    match (file, given) {
        (Some(_), Some(_)) => Err(usage("give the pair in one place: --pair-file, or PODPORTAL_PAIR")),
        (None, None) => Err(usage("give the pair: --pair-file FILE, or PODPORTAL_PAIR")),
        (None, Some(text)) => Ok(text),
        (Some(file), None) if file == Path::new("-") => {
            if !stdin {
                return Err(usage("the standard input has the bytes of the session: give the pair in PODPORTAL_PAIR"));
            }
            let mut text = Zeroizing::new(String::new());
            let read = std::io::stdin().lock().take(PAIR_MOST).read_to_string(&mut text);
            read.map_err(|_| config("the pair on the standard input cannot be read"))?;
            Ok(text)
        }
        (Some(file), None) if std::fs::symlink_metadata(file).is_err_and(|e| e.kind() == ErrorKind::NotFound) => {
            Err(Failure::new(Stage::Host, Class::NotFound, "the file of the pair is not there"))
        }
        (Some(file), None) => {
            let bytes = Zeroizing::new(pod_core::files::read_secret(file, PAIR_MOST).map_err(config)?);
            let text = std::str::from_utf8(&bytes).map_err(|_| config("the file of the pair is not text"))?;
            Ok(Zeroizing::new(text.to_string()))
        }
    }
}

impl WayFlags {
    /// The way out and the trust, from the flags and from `var`, the reader of the
    /// environment.
    pub fn open(&self, var: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Result<(Context, Trust), Failure> {
        let roots = self.ca_file.clone().or_else(|| var(ROOTS).filter(|file| !file.is_empty()).map(PathBuf::from));
        let trust = roots.map_or(Trust::Default, Trust::File);
        let rules = Rules { proxy_vars: &PROXIES, no_proxy_vars: &NO_PROXY_VARS_UPPER_FIRST, ..Rules::default() };
        let environment = Environment::read_with(var, rules);
        match &environment.proxy {
            Some(Setting { value: Err(_), origin }) => {
                return Err(config(format!("the proxy of {origin} is not a URL that this program can use")));
            }
            Some(Setting { value: Ok(proxy), origin })
                if proxy.has_credentials()
                    && proxy.kind() == ProxyKind::Http
                    && !self.allow_cleartext_proxy_password =>
            {
                return Err(config(format!(
                    "the proxy of {origin} has a password, and http:// sends it with no encryption: give an https:// \
                     proxy, or --allow-cleartext-proxy-password"
                )));
            }
            _ => {}
        }
        let words = pod_tls::Settings::new(pod_tls::Words::new("podportal"));
        let tls = Arc::new(pod_tls::Context::new(Arc::new(pod_tls::crypto::ring_classical()), words));
        let settings = pod_proxy::Settings::new("podportal", ProxyChoice::FromEnvironment(environment));
        let dialer = Dialer::new(settings, Arc::new(resolve::System::new())).with_proxy_tls(tls.clone(), trust.clone());
        let agent = concat!("podportal/", env!("CARGO_PKG_VERSION"));
        Ok((Context::new(Way::new(tls, Arc::new(dialer), agent), Cache::none()), trust))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(proxy: &[(&str, &str)], allow: bool) -> Result<(), String> {
        let way = WayFlags { ca_file: None, allow_cleartext_proxy_password: allow };
        let var = |name: &str| proxy.iter().find(|(var, _)| *var == name).map(|(_, value)| (*value).into());
        way.open(&var).map(drop).map_err(|e| e.chain())
    }

    /// A password goes to an http:// proxy only with the word of the user, and
    /// no line has the proxy or the password.
    #[test]
    fn a_proxy_password_does_not_go_in_clear() {
        let with = "http://user:hidden@proxy.test:3128";
        let why = opened(&[("HTTPS_PROXY", with)], false).unwrap_err();
        assert!(why.contains("HTTPS_PROXY") && why.contains("--allow-cleartext-proxy-password"), "{why}");
        assert!(!why.contains("hidden") && !why.contains("proxy.test"), "{why}");
        assert!(opened(&[("HTTPS_PROXY", with)], true).is_ok());
        assert!(opened(&[("https_proxy", "https://user:hidden@proxy.test")], false).is_ok());
        assert!(opened(&[("HTTP_PROXY", "http://proxy.test:3128")], false).is_ok());
        let why = opened(&[("http_proxy", "ftp://user:hidden@proxy.test")], false).unwrap_err();
        assert!(why.contains("http_proxy") && !why.contains("hidden") && !why.contains("proxy.test"), "{why}");
    }

    /// The first variable of the four that is set decides.
    #[test]
    fn the_first_proxy_variable_decides() {
        let bad = "http://user:hidden@proxy.test:3128";
        let good = "http://proxy.test:3128";
        for (n, first) in PROXIES.iter().enumerate() {
            for later in &PROXIES[n + 1..] {
                assert!(opened(&[(first, bad), (later, good)], false).unwrap_err().contains(first));
                assert!(opened(&[(first, good), (later, bad)], false).is_ok(), "{first} before {later}");
            }
        }
    }

    #[test]
    fn the_pair_comes_from_one_place() {
        let given = || Some(Zeroizing::new("{}".to_string()));
        assert_eq!(pair(None, given(), false).unwrap().as_str(), "{}");
        for (file, given, stdin) in [(None, None, true), (Some("-"), given(), true), (Some("-"), None, false)] {
            let failed = pair(file.map(Path::new), given, stdin).unwrap_err();
            assert_eq!(failed.class, Class::Usage, "{failed}");
        }
        assert_eq!(pair(Some(Path::new("/none/pair")), None, true).unwrap_err().class, Class::NotFound);
        assert_eq!(pair(Some(Path::new("/")), None, true).unwrap_err().class, Class::Config);
    }
}
