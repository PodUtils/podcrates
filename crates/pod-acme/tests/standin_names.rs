//! One certificate for several names against the stand-in CA (feature
//! `standin`): one order with an identifier for each name, each
//! authorization proven by TLS-ALPN-01 for its own name, one CSR and one
//! certificate with each name; the state and the renewal keyed by the set;
//! a CA that drops a name; a kept chain that lacks a name.

mod common;

use std::sync::Arc;

use common::{events, listener, places, provider};
use pod_acme::standin::{Plan, Standin};
use pod_acme::{Acme, Failed, Names};
use pod_tls::server::Served;
use rustls::client::danger::ServerCertVerifier as _;
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};

/// The names of a middleware, in the order of the caller.
const THREE: [&str; 3] =
    ["mw-lax-1.ssh.relay.podacme.test", "mw-lax-1.ts.relay.podacme.test", "mw-lax-1.iroh.relay.podacme.test"];

fn sorted(names: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    out.sort();
    out
}

fn acme(standin: &Standin, names: &[&str], places: &[std::path::PathBuf]) -> Acme {
    let (sink, _) = events();
    Acme::new(Names::new(names).unwrap(), Some(&standin.directory), standin.http().unwrap(), places, sink).unwrap()
}

/// The chain of `pem` verifies for `name` against the test CA alone.
fn verifies(standin: &Standin, pem: &str, name: &str) -> Result<(), String> {
    let chain = |text: &str| -> Vec<CertificateDer<'static>> {
        x509_parser::pem::Pem::iter_from_buffer(text.as_bytes())
            .filter_map(Result::ok)
            .filter(|block| block.label == "CERTIFICATE")
            .map(|block| CertificateDer::from(block.contents))
            .collect()
    };
    let mut roots = rustls::RootCertStore::empty();
    roots.add(chain(&standin.ca_pem).remove(0)).unwrap();
    let verifier =
        rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider()).build().unwrap();
    let certs = chain(pem);
    let name = ServerName::try_from(name.to_string()).unwrap();
    verifier
        .verify_server_cert(&certs[0], &certs[1..], &name, &[], UnixTime::now())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_order_of_three_names_proves_each_by_its_own_challenge_and_gives_one_certificate_of_three_sans() {
    pod_testkit::need_loopback!();
    let served = Served::new(None);
    let standin = Standin::start(provider(), Plan::new(listener(served.clone()).await)).await.unwrap();
    let places = places("names");
    let acme = acme(&standin, &THREE, &places);

    let leaf = acme.obtain(&served).await.expect("one certificate for the three names");
    let mut got = leaf.names.clone();
    got.sort();
    assert_eq!(got, sorted(&THREE), "one certificate with each name as a SAN");
    let seen = standin.seen();
    assert_eq!(seen.issued, [sorted(&THREE)], "one order, one CSR of the three names");
    let mut validated: Vec<(String, Result<(), String>)> = seen.validations.clone();
    validated.sort_by(|a, b| a.0.cmp(&b.0));
    let want: Vec<(String, Result<(), String>)> = sorted(&THREE).into_iter().map(|n| (n, Ok(()))).collect();
    assert_eq!(validated, want, "each authorization proven by TLS-ALPN-01 for its own name");
    assert!(seen.refusals.is_empty(), "{:?}", seen.refusals);

    let kept = std::fs::read_to_string(acme.store.pem_path()).unwrap();
    for name in THREE {
        verifies(&standin, &kept, name).unwrap_or_else(|why| panic!("the chain for {name}: {why}"));
    }
    assert!(verifies(&standin, &kept, "mw-lax-2.ssh.relay.podacme.test").is_err());
    let (_, held) = acme.held(pod_acme::order::now_secs()).unwrap().expect("held for the set");
    assert_eq!(held, leaf);
    assert!(served.current().is_some());
    let file = acme.store.pem_path().file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(file, format!("{}.pem", sorted(&THREE).join("+")));

    // The renewal is keyed by the set: the names in another order give the
    // same file, and the new certificate replaces the one of before.
    let again = self::acme(&standin, &[THREE[2], THREE[1], THREE[0]], &places);
    assert_eq!(again.store.pem_path(), acme.store.pem_path());
    assert!(again.held(pod_acme::order::now_secs()).unwrap().is_some(), "a restart serves the kept set at once");
    again.obtain(&served).await.expect("the renewal of the set");
    let renewed = std::fs::read_to_string(acme.store.pem_path()).unwrap();
    assert_ne!(renewed, kept, "the file of the set is replaced");
    let seen = standin.seen();
    assert_eq!(seen.issued, [sorted(&THREE), sorted(&THREE)]);
    assert_eq!(seen.validations.len(), 6);
    assert_eq!(seen.accounts.len(), 1, "one account for each set");

    // One name of the set is another set, with a file of its own.
    let one = self::acme(&standin, &[THREE[0]], &places);
    assert_ne!(one.store.pem_path(), acme.store.pem_path());
    assert!(one.held(pod_acme::order::now_secs()).unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_ca_that_drops_one_name_gives_a_failure_that_names_it_and_nothing_is_kept() {
    pod_testkit::need_loopback!();
    let served = Served::new(None);
    let mut plan = Plan::new(listener(served.clone()).await);
    plan.drop_name = Some(THREE[1].to_string());
    let standin = Standin::start(provider(), plan).await.unwrap();
    let acme = acme(&standin, &THREE, &places("dropped"));

    let failed = acme.obtain(&served).await.unwrap_err();
    let Failed::Ca(text) = &failed else { panic!("not a failure of the CA: {failed:?}") };
    assert!(text.ends_with(&format!(", not {}", THREE[1])), "{text}");
    assert_eq!(standin.seen().validations.len(), 3);
    assert!(served.current().is_none(), "nothing is served");
    assert!(acme.held(pod_acme::order::now_secs()).unwrap().is_none(), "nothing is kept");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kept_chain_that_lacks_one_name_of_the_set_is_not_held() {
    pod_testkit::need_loopback!();
    let served = Served::new(None);
    let standin = Standin::start(provider(), Plan::new(listener(served.clone()).await)).await.unwrap();
    let places = places("lacks");
    let two = acme(&standin, &THREE[..2], &places);
    two.obtain(&served).await.expect("a certificate of two names");
    assert!(two.held(pod_acme::order::now_secs()).unwrap().is_some());

    // The chain of two names in the file of the three: not held, so that
    // the next order asks for each name.
    let three = acme(&standin, &THREE, &places);
    std::fs::copy(two.store.pem_path(), three.store.pem_path()).unwrap();
    assert!(three.held(pod_acme::order::now_secs()).unwrap().is_none());
    three.obtain(&served).await.expect("the order of the three names");
    assert!(three.held(pod_acme::order::now_secs()).unwrap().is_some());
}
