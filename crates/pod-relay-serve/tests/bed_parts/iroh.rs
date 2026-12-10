//! An iroh 1.6 endpoint pair through one iroh relay alone: two endpoints of
//! `pod-iroh` with no UDP socket (`Udp::Off`), so that the relay carries
//! each byte. The far end takes the session of the near end and dials the
//! TCP target; the near end reads the greeting of the target and gets its
//! bytes back.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use iroh::{EndpointAddr, RelayUrl};
use pod_core::Resolve;
use pod_iroh::{ALPN, Options, Udp};
use pod_session::client::{self, Found};
use pod_session::{Ask, OsEntropy, Settings};
use pod_tls::Trust;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{ECHO_BYTES, GREETING, pattern};

/// One iroh relay and how to reach it.
#[derive(Clone)]
pub struct Relay {
    pub url: RelayUrl,
    /// The `iroh` token of the relay's gate.
    pub token: String,
    pub trust: Trust,
    pub resolve: Arc<dyn Resolve>,
}

/// The budget of the far end's sessions.
const BUDGET: usize = 16 << 20;

fn options(relay: &Relay, accepts: bool) -> Options {
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-bed"))));
    let mut options = Options::new(tls, relay.resolve.clone());
    options.relays = vec![relay.url.clone()];
    options.trust = relay.trust.clone();
    options.udp = Udp::Off;
    options.accepts = accepts;
    options.tokens = vec![(relay.url.clone(), relay.token.clone())];
    options
}

/// Run the pair through `relay` to the TCP target `target`, within `limit`
/// for each step. `Ok`: what the pair carried.
pub async fn pair(relay: &Relay, target: SocketAddr, limit: Duration) -> Result<String, String> {
    let within = |what: &'static str| move |_| format!("{what} did not end within {} s", limit.as_secs());
    let far = pod_iroh::bind(&options(relay, true)).await.map_err(|e| format!("the far end: {e}"))?;
    tokio::time::timeout(limit, far.online()).await.map_err(within("the home relay of the far end"))?;
    let near = pod_iroh::bind(&options(relay, false)).await.map_err(|e| format!("the near end: {e}"))?;
    let near_id = near.id();
    let open = move || async move { tokio::net::TcpStream::connect(target).await.map_err(|e| e.to_string()) };
    let admit = move |key: &iroh::PublicKey| *key == near_id;
    tokio::spawn(pod_iroh::far::serve(far.clone(), Settings::default(), BUDGET, open, admit));
    let addr = EndpointAddr::new(far.id()).with_relay_url(relay.url.clone());
    let connection = tokio::time::timeout(limit, near.connect(addr, ALPN))
        .await
        .map_err(within("the connection of the near end"))?
        .map_err(|e| format!("the near end did not connect: {e}"))?;
    let stream = pod_iroh::open_session(&connection).await.map_err(|e| format!("the session's stream: {e}"))?;
    let session = tokio::time::timeout(limit, client::start(stream, Ask::New, Settings::default(), &mut OsEntropy))
        .await
        .map_err(within("the handshake of the layer"))?
        .map_err(|e| format!("the handshake of the layer: {e}"))?;
    if !matches!(session.found(), Found::Layer { .. }) {
        return Err(format!("the far end gave no layer: {:?}", session.found()));
    }
    let (app, app_end) = tokio::io::duplex(256 * 1024);
    let run = tokio::spawn(session.run(app_end));
    let carried = tokio::time::timeout(limit, echo(app)).await.map_err(within("the echo through the relay"))?;
    run.abort();
    near.close().await;
    far.close().await;
    carried?;
    Ok(format!("{ECHO_BYTES} bytes each way between two endpoints with no UDP, through {}", relay.url))
}

/// Read the greeting, send [`ECHO_BYTES`] and read them back.
async fn echo(app: tokio::io::DuplexStream) -> Result<(), String> {
    let (mut r, mut w) = tokio::io::split(app);
    let mut greeting = vec![0u8; GREETING.len()];
    r.read_exact(&mut greeting).await.map_err(|e| format!("the greeting of the target: {e}"))?;
    if greeting != GREETING {
        return Err(format!("the target greeted with {:?}", String::from_utf8_lossy(&greeting)));
    }
    let out = pattern(ECHO_BYTES, 3);
    let sent = out.clone();
    let writer = tokio::spawn(async move { w.write_all(&sent).await });
    let mut back = vec![0u8; out.len()];
    r.read_exact(&mut back).await.map_err(|e| format!("the bytes back from the target: {e}"))?;
    writer.await.map_err(|e| e.to_string())?.map_err(|e| format!("the bytes to the target: {e}"))?;
    if back != out {
        return Err("the bytes that came back through the relay are not the bytes sent".into());
    }
    Ok(())
}
