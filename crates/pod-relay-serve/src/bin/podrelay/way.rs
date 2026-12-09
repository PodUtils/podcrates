//! The way out of the daemon's own fetches: ACME, the feed of DERP keys and
//! the list of keys of a URL. One client serves each of them. It goes
//! through the proxy of the host's variables, which the start reads once, as
//! the forward road reads them (`pod_relay_serve::ssh::Egress`); the loopback
//! and what `NO_PROXY` names go directly. Its trust is `--ca-file`, or the
//! default roots.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

use pod_core::{Class, Failure, Stage};
use pod_proxy::env::Environment;
use pod_proxy::{NO_PROXY_VARS, PROXY_VARS, ProxyChoice};

/// The proxy variables of this host, as the start read them: the name and
/// the value of each one that is set.
#[derive(Debug, Clone, Default)]
pub struct Vars(Vec<(&'static str, String)>);

impl Vars {
    /// The variables of `PROXY_VARS` and `NO_PROXY_VARS` that `var` gives.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Vars {
        let names = PROXY_VARS.iter().chain(NO_PROXY_VARS.iter());
        Vars(names.filter_map(|name| var(name).map(|value| (*name, value))).collect())
    }

    /// The value of `name`, if the start read one.
    pub fn get(&self, name: &str) -> Option<String> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())
    }
}

/// The client of the daemon's fetches, and their trust.
pub struct Way {
    pub client: pod_proxy::Client,
    pub trust: pod_tls::Trust,
    /// The words of the first line, where a proxy or a CA file is used.
    pub shown: Option<String>,
}

fn config(why: String) -> Failure {
    Failure::new(Stage::Host, Class::Config, why)
}

impl Way {
    /// The way of `vars`, with the trust of `ca_file`. A proxy that cannot
    /// be read and a CA file that gives no root stop the start (78).
    pub fn of(
        vars: &Vars,
        ca_file: Option<&Path>,
        provider: Arc<rustls::crypto::CryptoProvider>,
    ) -> Result<Way, Failure> {
        let env = Environment::read(&|name| vars.get(name).map(OsString::from));
        let mut said = Vec::new();
        if let Some(given) = &env.proxy {
            let proxy = given
                .value
                .as_ref()
                .map_err(|why| config(format!("the proxy of this host: {}: {why}", given.origin)))?;
            let but = match env.no_proxy {
                Some(_) => "but the loopback and what NO_PROXY names directly",
                None => "but the loopback directly",
            };
            // `proxy` shows its host and port alone, never its credentials.
            said.push(format!("through the {} proxy {proxy} of {}, {but}", proxy.kind.name(), given.origin));
        }
        let trust = match ca_file {
            Some(file) => {
                pod_tls::roots_from_bundle(file).map_err(|e| config(format!("--ca-file: {e}")))?;
                said.push(format!("with the trust of {} alone", file.display()));
                pod_tls::Trust::File(file.to_path_buf())
            }
            None => pod_tls::Trust::Default,
        };
        let shown = (!said.is_empty()).then(|| format!("its fetches {}", said.join(", ")));
        Ok(Way { client: client(provider, ProxyChoice::FromEnvironment(env)), trust, shown })
    }
}

/// A client with `proxy`: the system resolver, the roots of each request's
/// trust.
pub fn client(provider: Arc<rustls::crypto::CryptoProvider>, proxy: ProxyChoice) -> pod_proxy::Client {
    let words = pod_tls::Words::new("podrelay");
    let context = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(words)));
    let settings = pod_proxy::Settings::new("podrelay", proxy);
    let dial = Arc::new(pod_proxy::Dialer::new(settings, Arc::new(pod_proxy::resolve::System::new())));
    pod_proxy::Client::new(context, dial)
}

#[cfg(test)]
#[path = "way_tests.rs"]
mod tests;
