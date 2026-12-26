//! The conformance harness (`pod_relay_serve::conform`) against the daemon
//! on the loopback: each row of the three relays passes, with STUN and QUIC
//! address discovery on the caller's sockets and a target that greets; a
//! host given as the wrong relay fails the rows of its documents.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{NAMES, Running, TS_NAME, daemon};
use pod_derp::server::Admission;
use pod_relay_serve::conform::{self, Options, Report, Verdict};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A target on the loopback that sends an SSH line first.
async fn greeting() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = tcp.write_all(b"SSH-2.0-conform\r\n").await;
                let mut sink = vec![0u8; 4096];
                while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
            });
        }
    });
    port
}

/// The options of a run against `running`: each name on the loopback, the
/// certificate of the daemon alone as the trust.
fn options(running: &Running, tag: &str) -> Options {
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-conform-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ca = dir.join("ca.pem");
    std::fs::write(&ca, &running.cert).unwrap();
    let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
    let pins = NAMES.iter().chain([&TS_NAME]).map(|n| (n.to_string(), loopback)).collect();
    Options {
        resolve: Arc::new(pod_proxy::resolve::System::with_pins(pins)),
        trust: pod_tls::Trust::File(ca),
        provider: Arc::new(pod_tls::crypto::ring_classical()),
        target: None,
        stun_port: None,
        qad_port: None,
        limit: Duration::from_secs(20),
    }
}

fn hosts(running: &Running, given: &[&str]) -> Vec<conform::Host> {
    let port = running.at.port();
    given.iter().map(|h| conform::host(&format!("{h}:{port}")).unwrap()).collect()
}

/// The verdict of `case` of the row whose host starts with `host`.
fn verdict<'a>(report: &'a Report, host: &str, case: &str) -> &'a Verdict {
    let found = report.rows.iter().find(|r| r.host.starts_with(host) && r.case == case);
    &found.unwrap_or_else(|| panic!("no row {host} {case}:\n{}", report.text())).verdict
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_conform_row_of_the_three_relays_passes_on_the_daemon() {
    let running = daemon(Admission::Open, 64).await;
    let stun = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let stun_port = stun.local_addr().unwrap().port();
    let _stun = pod_relay_serve::udp::stun(stun, pod_turn::stun::Rates::default()).unwrap();
    let qad = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let qad_port = qad.local_addr().unwrap().port();
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let rates = pod_turn::stun::Rates::default();
    let _qad = pod_relay_serve::udp::quic(qad, running.served.clone(), provider, rates).await.unwrap();
    let mut options = options(&running, "pass");
    options.target = Some(format!("127.0.0.1:{}", greeting().await));
    options.stun_port = Some(stun_port);
    options.qad_port = Some(qad_port);
    let given = hosts(&running, &["ssh=derp.test", "iroh.test", TS_NAME]);
    let report = conform::run(&given, &options).await;
    let text = report.text();
    assert!(report.good(), "{text}");
    assert!(text.ends_with(": the hosts conform\n"), "{text}");
    for (host, case) in [
        ("derp.test", "health"),
        ("derp.test", "close codes"),
        ("derp.test", "routes"),
        ("derp.test", "limits"),
        ("derp.test", "mint"),
        ("derp.test", "wrong token refused"),
        ("derp.test", "wrong scope refused"),
        ("derp.test:", "token opens a session"),
        ("derp.test", "split http"),
        ("derp.test", "node token renews a pair"),
        ("derp.test", "limits in hello and ready"),
        ("iroh.test", "contract version"),
        ("iroh.test", "relays.json"),
        ("iroh.test", "routes"),
        ("iroh.test", "wrong scope refused"),
        ("iroh.test:", "token opens a session"),
        ("iroh.test", "iroh exchange"),
        ("iroh.test", "QUIC address discovery"),
        (TS_NAME, "close codes"),
        (TS_NAME, "DERP exchange"),
        (TS_NAME, "STUN"),
    ] {
        assert_eq!(verdict(&report, host, case), &Verdict::Pass, "{host} {case}:\n{text}");
    }
    assert!(matches!(verdict(&report, TS_NAME, "mint"), Verdict::NotSeen(_)), "{text}");
    let doc = report.json();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["rows"].as_array().map(Vec::len), Some(report.rows.len()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn conform_fails_a_host_of_another_relay_on_its_documents() {
    let running = daemon(Admission::Open, 64).await;
    // derp.test serves the documents of the ssh relay, not those of DERP.
    let given = hosts(&running, &["ts=derp.test"]);
    let mut options = options(&running, "fail");
    options.limit = Duration::from_secs(5);
    let report = conform::run(&given, &options).await;
    let text = report.text();
    assert!(!report.good(), "{text}");
    assert!(matches!(verdict(&report, "derp.test", "close codes"), Verdict::Fail(_)), "{text}");
    assert!(matches!(verdict(&report, "derp.test", "relays.json"), Verdict::Fail(_)), "{text}");
    assert!(matches!(verdict(&report, "derp.test", "STUN"), Verdict::Fail(_)), "a middleware with no STUN: {text}");
    assert_eq!(verdict(&report, "derp.test", "DERP exchange"), &Verdict::Pass, "{text}");
    assert_eq!(report.json()["ok"], false);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_closed_derp_with_no_admission_road_is_not_seen() {
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-conform-closed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let keys = dir.join("derp-keys");
    std::fs::write(&keys, "").unwrap();
    let running = daemon(Admission::File(keys), 64).await;
    let given = hosts(&running, &[TS_NAME]);
    let mut options = options(&running, "closed");
    options.limit = Duration::from_secs(5);
    let report = conform::run(&given, &options).await;
    let text = report.text();
    let row = report.rows.iter().find(|r| r.case == "DERP exchange").unwrap();
    assert!(!row.required, "{text}");
    let Verdict::NotSeen(words) = &row.verdict else { panic!("{text}") };
    assert!(words.contains("1008 not authorized") && words.contains("admits no key: POST /v1/admit"), "{text}");
}
