//! The test bed of the three relays (T-3111, GitHub #312): a stock
//! `tailscaled` pair forced through DERP region 900, an iroh 1.6 endpoint
//! pair through the iroh relay alone, and a session of the ssh relay, each
//! to one TCP target (`bed_parts`).
//!
//! On each push, the relays are the daemon on the loopback: the pair of
//! `tailscaled` needs the programs of `pod_testkit::headscale` (a host
//! without them skips, unless `POD_TESTKIT_HEADSCALE=required`), and no part
//! needs a secret. With `--ignored`, the relays are the operator's: the
//! hosts in `POD_BED_TS`, `POD_BED_IROH` and `POD_BED_SSH`, and a public TCP
//! target of the ssh relay in `POD_BED_TARGET` (`live.yml`, job `bed`). A
//! part that a live relay does not let in (no admission road, a mint for
//! nobody or for keys alone) is not seen, with the reason; a failure fails.

mod bed_parts;
mod common;

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use bed_parts::{iroh, say, tailnet};
use common::{NAMES, TS_NAME, daemon, iroh_token, options};
use pod_derp::server::Admission;
use pod_relay_core::contract::ts::{REGION_ID, STUN_PORT};
use pod_relay_serve::conform::{self, Verdict};
use pod_testkit::headscale::{Region, Tools};
use pod_testkit::{need_headscale, need_loopback};

/// The bound of the pings and of the first connection of the tailnet on
/// the loopback.
const TAILNET_WAIT: Duration = Duration::from_secs(90);

/// The bound of each step of the iroh pair.
const STEP: Duration = Duration::from_secs(60);

/// The tailnet pair through `region`, on a thread of its own: the nodes are
/// child processes that it waits for.
async fn tailnet_pair(
    tools: Tools,
    region: Region,
    target_port: u16,
    admit: impl Fn(&str) -> Result<(), Verdict> + Send + 'static,
    wait: Duration,
) -> Verdict {
    let run = tokio::task::spawn_blocking(move || tailnet::pair(&tools, region, target_port, &admit, wait));
    match run.await {
        Ok(Ok(pong)) => {
            eprintln!("bed: {pong}");
            Verdict::Pass
        }
        Ok(Err(verdict)) => verdict,
        Err(e) => Verdict::Fail(format!("the tailnet pair stopped: {e}")),
    }
}

/// The verdict of the iroh pair.
async fn iroh_pair(relay: &iroh::Relay, target: std::net::SocketAddr) -> Verdict {
    match iroh::pair(relay, target, pod_testkit::host::scaled(STEP)).await {
        Ok(carried) => {
            eprintln!("bed: {carried}");
            Verdict::Pass
        }
        Err(why) => Verdict::Fail(why),
    }
}

/// The verdict of a session of the ssh relay `host` to `options.target`:
/// the row of `podrelay conform` whose token opens a session.
async fn ssh_session(host: &conform::Host, options: &conform::Options) -> Verdict {
    let report = conform::run(std::slice::from_ref(host), options).await;
    let found = report.rows.iter().find(|r| r.case == "token opens a session");
    match found {
        Some(row) => row.verdict.clone(),
        None => Verdict::Fail(format!("no session was tried:\n{}", report.text())),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tailscaled_pair_pings_through_region_900_alone() {
    need_loopback!();
    let tools = need_headscale!();
    let running = daemon(Admission::Open, 64).await;
    let stun = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let stun_port = stun.local_addr().unwrap().port();
    let _stun = pod_relay_serve::udp::stun(stun, pod_turn::stun::Rates::default()).unwrap();
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-bed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cert = dir.join("daemon.pem");
    std::fs::write(&cert, &running.cert).unwrap();
    let region = Region {
        id: REGION_ID,
        code: "pod".into(),
        host: TS_NAME.into(),
        ipv4: Some(Ipv4Addr::LOCALHOST),
        port: running.at.port(),
        stun: Some(stun_port),
        roots: vec![cert],
    };
    let target = bed_parts::target().await;
    let wait = pod_testkit::host::scaled(TAILNET_WAIT);
    let verdict = tailnet_pair(tools, region, target.port(), |_| Ok(()), wait).await;
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(verdict, Verdict::Pass, "{}", say("tailscaled pair through region 900", &verdict));
    say("tailscaled pair through region 900", &verdict);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_iroh_pair_reaches_the_target_through_the_relay_alone() {
    let running = daemon(Admission::Open, 64).await;
    let pins = vec![(NAMES[1].to_string(), IpAddr::from(Ipv4Addr::LOCALHOST))];
    let relay = iroh::Relay {
        url: format!("https://{}:{}", NAMES[1], running.at.port()).parse().unwrap(),
        token: iroh_token(),
        trust: options(&running, "bed-iroh").trust,
        resolve: Arc::new(pod_proxy::resolve::System::with_pins(pins)),
    };
    let target = bed_parts::target().await;
    let verdict = iroh_pair(&relay, target).await;
    assert_eq!(verdict, Verdict::Pass, "{}", say("iroh pair through the relay alone", &verdict));
    say("iroh pair through the relay alone", &verdict);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_of_the_ssh_relay_reaches_the_target() {
    let running = daemon(Admission::Open, 64).await;
    let mut options = options(&running, "bed-ssh");
    options.target = Some(bed_parts::target().await.to_string());
    let host = conform::host(&format!("ssh={}:{}", NAMES[0], running.at.port())).unwrap();
    let verdict = ssh_session(&host, &options).await;
    assert_eq!(verdict, Verdict::Pass, "{}", say("ssh session to the target", &verdict));
    say("ssh session to the target", &verdict);
}

/// A host of the live bed from the variable `name`.
fn live_host(name: &str) -> conform::Host {
    let text = std::env::var(name).unwrap_or_else(|_| panic!("the live bed needs the host in {name}"));
    conform::host(&text).unwrap_or_else(|why| panic!("{name}: {why}"))
}

/// The roots of the system, which the nodes trust beside the CA of the run.
fn system_roots() -> std::path::PathBuf {
    let file = std::env::var_os("SSL_CERT_FILE").unwrap_or_else(|| "/etc/ssl/certs/ca-certificates.crt".into());
    std::path::PathBuf::from(file)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "live: the operator's relays (live.yml, job bed)"]
async fn the_operator_s_relays_carry_each_pair() {
    let (ts, iroh_host, ssh) = (live_host("POD_BED_TS"), live_host("POD_BED_IROH"), live_host("POD_BED_SSH"));
    let options = conform::Options {
        resolve: Arc::new(pod_proxy::resolve::System::new()),
        trust: pod_tls::Trust::Default,
        provider: Arc::new(pod_tls::crypto::ring_classical()),
        target: std::env::var("POD_BED_TARGET").ok().filter(|t| !t.is_empty()),
        stun_port: None,
        qad_port: None,
        limit: Duration::from_secs(20),
    };
    let target = bed_parts::target().await;
    let mut lines = Vec::new();

    let tools = need_headscale!();
    let region = Region {
        id: REGION_ID,
        code: "bed".into(),
        host: ts.name.clone(),
        ipv4: None,
        port: ts.port,
        stun: Some(STUN_PORT),
        roots: vec![system_roots()],
    };
    let handle = tokio::runtime::Handle::current();
    let (admit_host, admit_options) = (ts.clone(), options.clone());
    let admit = move |key: &str| handle.block_on(conform::admit(&admit_host, &admit_options, key));
    let wait = conform::ADMIT_WAIT + Duration::from_secs(60);
    let verdict = tailnet_pair(tools, region, target.port(), admit, wait).await;
    lines.push((say(&format!("tailscaled pair through region 900 at {}", ts.authority()), &verdict), verdict));

    let verdict = match conform::token(&iroh_host, &options).await {
        Ok(token) => {
            let url = format!("https://{}", iroh_host.authority()).parse().unwrap();
            let relay = iroh::Relay { url, token, trust: options.trust.clone(), resolve: options.resolve.clone() };
            iroh_pair(&relay, target).await
        }
        Err(verdict) => verdict,
    };
    lines.push((say(&format!("iroh pair through {}", iroh_host.authority()), &verdict), verdict));

    let verdict = match options.target {
        Some(_) => ssh_session(&ssh, &options).await,
        None => Verdict::NotSeen("POD_BED_TARGET gives no public TCP target for the ssh relay".into()),
    };
    lines.push((say(&format!("ssh session through {}", ssh.authority()), &verdict), verdict));

    let failed: Vec<&str> = lines.iter().filter(|(_, v)| matches!(v, Verdict::Fail(_))).map(|(l, _)| &**l).collect();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
