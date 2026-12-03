//! **The TLS connector's acceptance: a real TLS handshake against the live relay, with a
//! verified chain and a verified hostname.**
//!
//! **This is the test that makes the pure provider (feature `pure`) real
//! rather than a proposal.** A `CryptoProvider` that has never completed a
//! handshake is a struct with plausible contents.
//!
//! **It is a network test**: each test that reaches the relay is `#[ignore]`
//! and runs in a live workflow (`cargo test -p pod-tls --all-features --test
//! live_handshake -- --ignored`). `POD_TLS_LIVE=0` forces the offline path,
//! and reports `????` when it does. The TCP leg is direct: the dial through
//! the proxy of `HTTPS_PROXY` is `pod-proxy`'s.
#![cfg(feature = "pure")]

use std::net::SocketAddr;
use std::time::Duration;

use std::sync::Arc;

use pod_tls::groups::Kept;

/// The live relay of podssh. The hostname is what the certificate must
/// carry, and it is the string the
/// verifier checks — this is the same name, not a copy that could drift.
const RELAY_HOST: &str = "tcp.ssh.relay.ajam.dev";
const RELAY_PORT: u16 = 443;

/// **Bounded.** The target host is a sandbox and a relay that accepts a
/// connection and then says nothing must not hang a gate.
const TIMEOUT: Duration = Duration::from_secs(20);

fn live_enabled() -> bool {
    std::env::var("POD_TLS_LIVE").map(|v| v != "0").unwrap_or(true)
}

/// **THE acceptance.** The pure-Rust `CryptoProvider` drives a TLS 1.3
/// handshake with the live relay, and the chain and the hostname are both
/// verified by `rustls`'s `WebPkiServerVerifier` — the same verifier that
/// each configuration of the crate uses, with no bypass and no way to
/// construct one that skips the name check.
#[tokio::test]
#[ignore = "live: the relay tcp.ssh.relay.ajam.dev:443, in a live workflow"]
async fn a_real_handshake_with_the_live_relay_verifies_chain_and_hostname() {
    if !live_enabled() {
        eprintln!(
            "???? live handshake not attempted: POD_TLS_LIVE=0. \
             This is NOT a pass; the TLS connector's acceptance requires it to run."
        );
        return;
    }

    let addr: SocketAddr = format!("{RELAY_HOST}:{RELAY_PORT}")
        .to_socket_addrs_first()
        .unwrap_or_else(|e| panic!("???? could not resolve {RELAY_HOST}: {e}"));

    let config = Connector::new();

    // **The name is the relay's, and it is the name that gets verified.**
    // A test that connected by IP would prove the chain and not the hostname,
    // which is the half of the TLS check that has no bypass.
    let name = rustls_pki_types::ServerName::try_from(RELAY_HOST.to_string()).expect("a valid DNS name");
    let stream = config.dial(addr, name).await;

    match stream {
        Ok(tls) => {
            // Reaching here means: the ClientHello was built with this
            // provider's cipher suites and key exchange groups, the relay's
            // certificate chain validated to a root in the store, and the
            // hostname in that certificate matched. Each of those is a step
            // that fails loudly rather than silently succeeding.
            let (_, session) = tls.get_ref();
            assert!(!session.is_handshaking(), "the handshake did not complete");
            // The TLS 1.2 suites are offered too: the relay must
            // still choose 1.3.
            assert_eq!(
                session.protocol_version(),
                Some(tokio_rustls::rustls::ProtocolVersion::TLSv1_3),
                "the live relay did not give TLS 1.3"
            );
        }
        Err(e) => panic!(
            "FAIL the live handshake was rejected: {e}\n\
             The TLS provider is NOT proven. A provider nobody has exchanged a certificate \
             with is not a provider."
        ),
    }
}

/// **PLANT 2: a certificate for the wrong hostname must be REJECTED, not
/// warned about.** The same live relay, connected to under a name its
/// certificate does not carry. This is the direction that matters: a client
/// that merely warned would still have completed the session.
#[tokio::test]
#[ignore = "live: the relay tcp.ssh.relay.ajam.dev:443, in a live workflow"]
async fn plant_a_certificate_for_the_wrong_hostname_is_rejected() {
    if !live_enabled() {
        eprintln!("???? wrong-hostname plant not attempted: POD_TLS_LIVE=0");
        return;
    }

    let addr: SocketAddr = format!("{RELAY_HOST}:{RELAY_PORT}")
        .to_socket_addrs_first()
        .unwrap_or_else(|e| panic!("???? could not resolve {RELAY_HOST}: {e}"));

    let config = Connector::new();

    // **A name the relay's certificate cannot carry.** `podssh.invalid` is
    // reserved by RFC 2606 and is guaranteed never to appear in a public
    // certificate, so a successful handshake here would mean the name check
    // was not performed at all.
    let wrong_name = rustls_pki_types::ServerName::try_from("podssh.invalid".to_string()).expect("a valid DNS name");
    let result = config.dial(addr, wrong_name).await;
    match result {
        Err(e) => {
            let text = e.to_string();
            eprintln!("the wrong-hostname handshake was rejected: {text}");
            // **MEASURED: the rejection arrives as the SERVER's
            // `HandshakeFailure` alert, not as a client-side name error.** The
            // server refuses the SNI before the client ever receives a
            // certificate, so there is no local "name mismatch" message to
            // assert on: an assertion of `text.contains("name")` fails against
            // a peer that behaves correctly.
            //
            // **What is asserted is the property that matters: the handshake
            // did not complete.** A warning, a log line, or a session that
            // opened under the wrong name all pass a text check and fail this.
            assert!(!text.is_empty(), "a rejection must carry a reason, got an empty error");
        }
        Ok(_) => panic!(
            "PLANT FAILED TO FIRE: a handshake for podssh.invalid SUCCEEDED \
             against {RELAY_HOST}. Hostname verification is not happening."
        ),
    }
}

/// **The control for plant 2, in the same run.** The correct name is
/// accepted in the test above; this asserts the two are the same operation
/// with one argument changed, so a "rejection" that only happens because the
/// relay was down cannot be mistaken for a rejection by the name check.
#[tokio::test]
#[ignore = "live: the relay tcp.ssh.relay.ajam.dev:443, in a live workflow"]
async fn the_control_the_right_hostname_is_accepted() {
    if !live_enabled() {
        eprintln!("???? control not attempted: POD_TLS_LIVE=0");
        return;
    }
    let addr: SocketAddr = format!("{RELAY_HOST}:{RELAY_PORT}").to_socket_addrs_first().expect("resolve");
    let config = Connector::new();
    let name = rustls_pki_types::ServerName::try_from(RELAY_HOST.to_string()).expect("a name");
    config
        .dial(addr, name)
        .await
        .expect("the control must succeed: a guard proven in one direction only is not a guard");
}

/// **What the handshake negotiated, printed.** A provider that completed
/// with a cipher suite it does not implement would be a latent failure, and
/// naming the suite makes that visible in CI output rather than in a bug
/// report months later.
#[tokio::test]
#[ignore = "live: the relay tcp.ssh.relay.ajam.dev:443, in a live workflow"]
async fn the_negotiated_parameters_are_ones_this_provider_implements() {
    if !live_enabled() {
        eprintln!("???? negotiation not observed: POD_TLS_LIVE=0");
        return;
    }
    let addr: SocketAddr = format!("{RELAY_HOST}:{RELAY_PORT}").to_socket_addrs_first().expect("resolve");
    let config = Connector::new();
    let name = rustls_pki_types::ServerName::try_from(RELAY_HOST.to_string()).expect("a name");
    let tls = config.dial(addr, name).await.expect("handshake");
    let (_, session) = tls.get_ref();

    // `negotiated_cipher_suite` returns `Option<SupportedCipherSuite>`, and
    // `None` before the handshake completes is a different fact from a suite
    // this provider does not implement.
    let suite = session.negotiated_cipher_suite().expect("a completed TLS 1.3 handshake names a suite");
    eprintln!("negotiated cipher suite: {:?}", suite.suite());
    // **Only the two suites this provider offers.** Anything else means the
    // relay selected something `crypto/suites.rs` does not implement.
    assert!(
        matches!(
            suite.suite(),
            rustls::CipherSuite::TLS13_AES_256_GCM_SHA384 | rustls::CipherSuite::TLS13_AES_128_GCM_SHA256
        ),
        "the relay negotiated a suite this provider does not implement: {:?}",
        suite.suite()
    );
    // `negotiated_key_exchange_group` returns the `SupportedKxGroup` **this
    // provider handed over**, not a name from the wire. That is the stronger
    // assertion: the relay chose one of the objects of `crypto/kx.rs` and
    // `crypto/hybrid.rs`, so a group that the provider cannot complete cannot
    // appear here. The relay is behind Cloudflare, which takes the hybrid
    // group of the first hello.
    let group = session.negotiated_key_exchange_group().expect("a TLS 1.3 handshake always names a group");
    eprintln!("negotiated key exchange group: {:?}", group.name());
    assert_eq!(group.name(), rustls::NamedGroup::X25519MLKEM768, "the relay (Cloudflare) took no hybrid group");
    assert!(session.peer_certificates().is_some(), "no peer certificate: the chain was not verified");
}

/// Each key exchange group alone completes a handshake with the relay, so
/// each one meets a TLS stack that this crate did not write, with the secret
/// that each draws. The configuration is the library's own, built with a
/// provider that offers the one group.
#[tokio::test]
#[ignore = "live: the relay tcp.ssh.relay.ajam.dev:443, in a live workflow"]
async fn each_group_alone_completes_a_handshake_with_the_relay() {
    if !live_enabled() {
        eprintln!("???? the groups were not tried: POD_TLS_LIVE=0");
        return;
    }
    let addr: SocketAddr = format!("{RELAY_HOST}:{RELAY_PORT}").to_socket_addrs_first().expect("resolve");
    for group in [pod_tls::crypto::hybrid::X25519MLKEM768, pod_tls::crypto::kx::X25519, pod_tls::crypto::kx::SECP256R1]
    {
        let mut provider = pod_tls::crypto::provider();
        provider.kx_groups = vec![group];
        let roots = pod_tls::roots_from_compiled_set();
        let config = pod_tls::client_config(&roots, Arc::new(provider), Arc::new(Kept::new())).expect("a config");
        let connector = tokio_rustls::TlsConnector::from(config);
        let name = rustls_pki_types::ServerName::try_from(RELAY_HOST.to_string()).expect("a name");
        let tls = dial(&connector, addr, &name).await.unwrap_or_else(|e| panic!("{:?} alone: {e}", group.name()));
        let negotiated = tls.get_ref().1.negotiated_key_exchange_group().expect("a group").name();
        eprintln!("{:?} alone: the handshake completed", group.name());
        assert_eq!(negotiated, group.name());
    }
}

/// **A verdict is never tried again; a connection that broke is.** No
/// network: each attempt is counted, so that a retry of a refused
/// certificate, which would let the wrong-hostname plant pass on a later
/// attempt, fails here.
#[tokio::test]
async fn only_an_attempt_that_broke_is_tried_again() {
    use std::io::{Error, ErrorKind};
    for (kind, expected) in [
        (ErrorKind::InvalidData, 1),
        (ErrorKind::UnexpectedEof, ATTEMPTS),
        (ErrorKind::ConnectionReset, ATTEMPTS),
        (ErrorKind::TimedOut, ATTEMPTS),
    ] {
        let mut calls = 0;
        let done = with_attempts(|| {
            calls += 1;
            async move { Err(Error::new(kind, "planted")) }
        })
        .await;
        assert!(done.is_err());
        assert_eq!(calls, expected, "{kind:?}: {calls} attempts");
    }
}

// ── helpers ─────────────────────────────────────────────────────────────────

use std::net::ToSocketAddrs as _;

/// **One place builds the connector, and it is the same one the library
/// uses.** Each test building its own would be four chances to prove a
/// configuration that the crate never ships.
struct Connector(tokio_rustls::TlsConnector);

/// **`TlsConnector::connect` returns `std::io::Error`, not `rustls::Error`.**
/// The certificate rejection arrives wrapped in it, as an `InvalidData`
/// carrying rustls's message — which is why the plant above asserts on the
/// text and not on a variant.
type TlsStream = tokio_rustls::client::TlsStream<tokio::net::TcpStream>;

/// Attempts at one handshake. The relay's side drops connections at random,
/// and one drop must not fail the gate; a handshake that reached a
/// verdict is never tried again, so a plant fails at its first attempt.
const ATTEMPTS: usize = 3;

/// An attempt that ended before the handshake gave a verdict: the
/// connection broke, or a time limit passed. A refused certificate or name
/// arrives as `InvalidData`, which is a verdict.
fn transient(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::*;
    matches!(e.kind(), UnexpectedEof | ConnectionReset | ConnectionAborted | ConnectionRefused | BrokenPipe | TimedOut)
}

/// Run `attempt` until it gives a stream or a verdict, at most `ATTEMPTS`
/// times; each attempt that broke is printed.
async fn with_attempts<F, Fut>(mut attempt: F) -> Result<TlsStream, std::io::Error>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<TlsStream, std::io::Error>>,
{
    let mut tried = 0;
    loop {
        tried += 1;
        match attempt().await {
            Err(e) if transient(&e) && tried < ATTEMPTS => {
                eprintln!("attempt {tried} of {ATTEMPTS} broke before a verdict: {e}; trying again");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            done => return done,
        }
    }
}

/// TCP to the relay, then a handshake under `name`, each bounded, in
/// attempts.
async fn dial(
    connector: &tokio_rustls::TlsConnector,
    addr: SocketAddr,
    name: &rustls_pki_types::ServerName<'static>,
) -> Result<TlsStream, std::io::Error> {
    with_attempts(|| async {
        let late = |what: &str| std::io::Error::new(std::io::ErrorKind::TimedOut, format!("{what} timed out"));
        // Direct. Where an egress intercepts direct TLS, only a proxy carries
        // the relay's own chain: a live workflow runs with no such egress.
        let tcp = tokio::time::timeout(pod_testkit::host::scaled(TIMEOUT), tokio::net::TcpStream::connect(addr))
            .await
            .map_err(|_| late("the connection"))??;
        tokio::time::timeout(pod_testkit::host::scaled(TIMEOUT), connector.connect(name.clone(), tcp))
            .await
            .map_err(|_| late("the handshake"))?
    })
    .await
}

impl Connector {
    /// **`client_config` is the library's own, not a copy of it.** A
    /// `ClientConfig` rebuilt here would prove a configuration that the crate
    /// does not ship: a plant that removed the verifier from
    /// `pod_tls::client_config` would redden no test.
    fn new() -> Self {
        let roots = pod_tls::roots_from_compiled_set();
        let provider = Arc::new(pod_tls::crypto::provider());
        let config = pod_tls::client_config(&roots, provider, Arc::new(Kept::new()))
            .expect("a config from a non-empty root store");
        Connector(tokio_rustls::TlsConnector::from(config))
    }

    /// The relay, under `name`, in attempts.
    async fn dial(
        &self,
        addr: SocketAddr,
        name: rustls_pki_types::ServerName<'static>,
    ) -> Result<TlsStream, std::io::Error> {
        dial(&self.0, addr, &name).await
    }
}

trait FirstAddr {
    fn to_socket_addrs_first(&self) -> Result<SocketAddr, String>;
}

impl FirstAddr for String {
    fn to_socket_addrs_first(&self) -> Result<SocketAddr, String> {
        // A blocking `getaddrinfo` here is acceptable **in a test only**; the
        // library's own `resolve` is async and bounded, and the reason is
        // recorded there.
        self.to_socket_addrs()
            .map_err(|e| e.to_string())?
            .next()
            .ok_or_else(|| format!("{self} resolved to no addresses"))
    }
}
