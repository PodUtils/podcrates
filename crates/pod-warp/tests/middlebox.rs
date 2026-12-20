//! Regression tests for foreign-CA middlebox pin mismatches: skip
//! `register::get_device()` when a foreign CA intercepts TLS, keep calling it
//! when Cloudflare's issuer rotates keys, persist direct-stopped state across
//! sessions for `LEG_TTL`, and honor `--no-relay`.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use common::edge::{self, Edge};
use common::{Kept, Moved};
use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::{DerSignature, SigningKey};
use pod_core::Dial;
use pod_testkit::stand;
use pod_warp::Warp;
use pod_warp::der::{BIT_STRING, ECDSA_SHA256_ALG, INTEGER, SEQUENCE, VERSION_TAG, pkcs8, spki_p256, time, tlv};
use pod_warp::leg::{self, LEG_TTL, Leg, Relay};
use rustls::sign::CertifiedKey;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::net::TcpListener;
use tokio::task::AbortHandle;
use tokio_rustls::TlsAcceptor;

const RELAY: &str = "https://relay.example";

/// A stand-in TLS front door presenting a self-signed P-256 certificate with
/// a custom X.509 Issuer (`O=` and `CN=`) and a key that does not match the
/// device's pinned key.
struct FakeDoor {
    addr: SocketAddr,
    task: AbortHandle,
}

impl Drop for FakeDoor {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn rdn(oid: &[u8], value: &str) -> Vec<u8> {
    let attr = tlv(SEQUENCE, &[oid, &tlv(0x0c, value.as_bytes())].concat());
    tlv(0x31, &attr)
}

fn issuer_name(org: &str, cn: &str) -> Vec<u8> {
    const O: [u8; 5] = [0x06, 0x03, 0x55, 0x04, 0x0a];
    const CN: [u8; 5] = [0x06, 0x03, 0x55, 0x04, 0x03];
    tlv(SEQUENCE, &[rdn(&O, org), rdn(&CN, cn)].concat())
}

fn cert_with_issuer(org: &str, cn: &str) -> (CertificateDer<'static>, PrivateKeyDer<'static>) {
    let mut scalar = [0u8; 32];
    let mut entropy = pod_core::entropy::OsEntropy;
    use pod_core::entropy::Entropy as _;
    entropy.fill(&mut scalar).unwrap();
    let key = SigningKey::from_bytes((&scalar).into()).unwrap();
    let point = key.verifying_key().to_sec1_point(false);
    let spki = spki_p256(point.as_bytes());
    let issuer = issuer_name(org, cn);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let algorithm = tlv(SEQUENCE, &ECDSA_SHA256_ALG);
    let tbs = tlv(
        SEQUENCE,
        &[
            tlv(VERSION_TAG, &tlv(INTEGER, &[2])),
            tlv(INTEGER, &[1]),
            algorithm.clone(),
            issuer.clone(),
            tlv(SEQUENCE, &[time(now - 60), time(now + 86_400)].concat()),
            issuer,
            spki,
        ]
        .concat(),
    );
    let sig: DerSignature = key.sign(&tbs);
    let signature = tlv(BIT_STRING, &[&[0u8][..], sig.as_bytes()].concat());
    let cert_der = tlv(SEQUENCE, &[tbs, algorithm, signature].concat());
    let pkcs8_der = pkcs8::write(&scalar, point.as_bytes());
    (CertificateDer::from(cert_der), PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8_der)))
}

impl FakeDoor {
    async fn start(org: &str, cn: &str) -> FakeDoor {
        let (cert, key) = cert_with_issuer(org, cn);
        let provider = common::provider();
        let signing = provider.key_provider.load_private_key(key).unwrap();
        let certified = Arc::new(CertifiedKey::new(vec![cert], signing));
        let mut config = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(SingleCert(certified)));
        config.alpn_protocols = vec![pod_warp::tls::ALPN_H2.to_vec()];
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            loop {
                let tcp = common::accept(&listener).await;
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let _ = acceptor.accept(tcp).await;
                });
            }
        });
        FakeDoor { addr, task: task.abort_handle() }
    }
}

#[derive(Debug)]
struct SingleCert(Arc<CertifiedKey>);

impl rustls::server::ResolvesServerCert for SingleCert {
    fn resolve(&self, _hello: rustls::server::ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

fn to(addr: SocketAddr) -> Arc<Moved> {
    Moved::new(vec![(edge::door_v4(), addr), (edge::door_v6(), addr)])
}

async fn world() -> (stand::warp::Api, stand::Stand, Edge) {
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    let edge = Edge::start(api.clone(), Vec::new()).await;
    api.serve_key(&edge.pem());
    let served = stand::http(api.handler()).unwrap();
    (api, served, edge)
}

async fn device(served: &stand::Stand, direct: Arc<dyn Dial>, relay: Option<Relay>) -> (Warp, Arc<Kept>) {
    let (mut settings, kept) = common::settings(&format!("http://{}", served.addr()), direct);
    settings.relay = relay;
    let warp = Warp::register(settings).await.unwrap();
    (warp, kept)
}

fn decided(kept: &Kept, outcome: &str) -> bool {
    kept.decisions.lock().unwrap().iter().any(|(d, o)| d == "warp.leg" && o == outcome)
}

/// Foreign-CA pin mismatch makes zero `get_device()` API calls, falls back to
/// the relay immediately, and marks the direct path stopped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn foreign_ca_pin_mismatch_skips_device_get_and_falls_back_to_relay() {
    pod_testkit::need_loopback!();
    let (api, served, edge) = world().await;
    let middlebox = FakeDoor::start("Corporate Proxy", "Egress MITM CA").await;
    let direct = to(middlebox.addr);
    let through = to(edge.addr);
    let mut relay = Relay::new(through.clone(), RELAY);
    relay.delay = Duration::from_secs(60);
    let (warp, kept) = device(&served, direct.clone(), Some(relay)).await;

    warp.open_session().await.unwrap();

    assert_eq!(api.asked("GET"), 0, "foreign CA must not re-read the device record");
    assert_eq!(direct.dials.load(Ordering::SeqCst), 1);
    assert_eq!(through.dials.load(Ordering::SeqCst), 1);
    assert_eq!(warp.leg(), Some(Leg::Relay));
    assert!(warp.direct_stopped(), "middlebox failure stops the direct path");
    assert_eq!(warp.take_leg_change(), Some(Leg::Relay));
    let pin_events: Vec<String> =
        kept.events.lock().unwrap().iter().filter(|e| e.kind == "warp.pin").map(|e| e.text.clone()).collect();
    assert!(!pin_events.is_empty());
    assert!(pin_events.iter().any(|t| t.contains("middlebox")), "{pin_events:?}");
    assert!(pin_events.iter().all(|t| !t.contains("device record is read again")), "{pin_events:?}");
}

/// A Cloudflare-issuer pin mismatch still calls `get_device()` so legitimate
/// key rotation heals on the direct leg.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cloudflare_issuer_pin_mismatch_still_calls_get_device() {
    pod_testkit::need_loopback!();
    let (api, served, edge) = world().await;
    let wrong_cf = FakeDoor::start("Cloudflare, Inc.", "2024-02-27 Self-Signed Root").await;
    let direct = Moved::with_first(
        vec![(edge::door_v4(), edge.addr), (edge::door_v6(), edge.addr)],
        vec![(edge::door_v4(), wrong_cf.addr)],
    );
    let (warp, _kept) = device(&served, direct.clone(), None).await;

    warp.open_session().await.unwrap();

    assert_eq!(api.asked("GET"), 1, "Cloudflare issuer must still re-read the device record");
    assert_eq!(warp.leg(), Some(Leg::Direct));
    assert!(!warp.direct_stopped());
}

/// Second session after a middlebox failure skips the direct leg completely
/// (0 direct dials, 0 API GETs), persists cleanly via `leg_text_with`,
/// respects `LEG_TTL` expiry, and with no relay still reports the middlebox
/// hint without calling `get_device()`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn second_session_after_middlebox_skips_direct_and_respects_ttl() {
    pod_testkit::need_loopback!();
    let (api, served, edge) = world().await;
    let middlebox = FakeDoor::start("Corporate Proxy", "Egress MITM CA").await;
    let direct = to(middlebox.addr);
    let through = to(edge.addr);
    let mut relay = Relay::new(through.clone(), RELAY);
    relay.delay = Duration::from_secs(60);
    let (warp, kept) = device(&served, direct.clone(), Some(relay.clone())).await;

    // Session 1: direct hits middlebox once, relay wins.
    warp.open_session().await.unwrap();
    assert_eq!(direct.dials.load(Ordering::SeqCst), 1);
    assert_eq!(through.dials.load(Ordering::SeqCst), 1);
    assert_eq!(api.asked("GET"), 0);
    assert!(warp.direct_stopped());

    // Session 2 on the same Warp: skips direct completely.
    warp.open_session().await.unwrap();
    assert_eq!(direct.dials.load(Ordering::SeqCst), 1, "direct must not be dialled again");
    assert_eq!(through.dials.load(Ordering::SeqCst), 2);
    assert_eq!(api.asked("GET"), 0);
    assert!(decided(&kept, "relay-only"), "{:?}", kept.decisions.lock().unwrap());

    // Persisted leg file reloaded on a fresh Warp skips direct from session 1.
    let now = 1_800_000_000;
    let saved = leg::leg_text_with(Leg::Relay, now - 30, RELAY, warp.direct_stopped());
    let state = leg::leg_state_from(&saved, now, RELAY);
    assert!(state.relay_first && state.direct_stopped);
    let direct2 = to(middlebox.addr);
    let through2 = to(edge.addr);
    relay.dial = through2.clone();
    let mut settings2 = warp.settings().clone();
    settings2.way.dial = direct2.clone();
    settings2.relay = Some(relay);
    let fresh = Warp::from_parts(settings2, warp.device().clone(), warp.identity().clone())
        .with_relay_first(state.relay_first)
        .with_direct_stopped_for(state.direct_stopped_remaining);
    fresh.open_session().await.unwrap();
    assert_eq!(direct2.dials.load(Ordering::SeqCst), 0, "reloaded direct_stopped skips direct");
    assert_eq!(through2.dials.load(Ordering::SeqCst), 1);
    assert_eq!(api.asked("GET"), 0);

    // Expiry at LEG_TTL re-enables direct attempts.
    let expired = leg::leg_state_from(&saved, now - 30 + LEG_TTL.as_secs(), RELAY);
    assert!(!expired.direct_stopped && !expired.relay_first);

    // Without a relay (--no-relay), direct is still attempted and fails cleanly with 0 API GETs.
    let direct3 = to(middlebox.addr);
    let mut no_relay_settings = warp.settings().clone();
    no_relay_settings.way.dial = direct3.clone();
    no_relay_settings.relay = None;
    let no_relay =
        Warp::from_parts(no_relay_settings, warp.device().clone(), warp.identity().clone()).with_direct_stopped(true);
    let err = no_relay.open_session().await.err().expect("no relay behind middlebox must fail");
    assert_eq!(direct3.dials.load(Ordering::SeqCst), 1);
    assert_eq!(api.asked("GET"), 0);
    assert!(err.chain().contains("middlebox"), "{}", err.chain());
}
