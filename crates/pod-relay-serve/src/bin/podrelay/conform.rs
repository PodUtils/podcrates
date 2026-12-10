//! `podrelay conform HOST...`: the conformance harness of the relays
//! (`pod_relay_serve::conform`), its flags and its output.

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_relay_serve::conform::{self, Host, Options};

use crate::manual::{EXIT_FAILED, EXIT_OK};

#[derive(clap::Args, Debug, Clone)]
pub struct Args {
    /// A target that sends a line first, an sshd, as HOST:PORT. With it, a
    /// token opens a whole session of the ssh relay. With none, the check
    /// asks the relay only whether it takes the token, and the relay dials
    /// nothing.
    #[arg(long, value_name = "HOST:PORT")]
    pub target: Option<String>,
    /// Connect to IP for the host NAME, in place of the address that DNS
    /// gives. Give it again for each name.
    #[arg(long = "addr", value_name = "NAME=IP")]
    pub addrs: Vec<String>,
    /// Trust the certificates of this PEM file alone, in place of the
    /// default roots.
    #[arg(long, value_name = "FILE")]
    pub ca_file: Option<PathBuf>,
    /// The UDP port of STUN of each host of the ts relay, in place of 3478.
    /// A Worker is then checked too.
    #[arg(long, value_name = "PORT")]
    pub stun_port: Option<u16>,
    /// The UDP port of QUIC address discovery of each host of the iroh
    /// relay, in place of 7842. A Worker is then checked too.
    #[arg(long, value_name = "PORT")]
    pub qad_port: Option<u16>,
    /// The time limit of each check, in seconds.
    #[arg(long, value_name = "SECONDS", default_value_t = 15)]
    pub timeout: u64,
    /// Write the rows as one JSON object.
    #[arg(long)]
    pub json: bool,
    /// The hosts: NAME, NAME:PORT or https://NAME, with RELAY= before it
    /// (ssh, ts or iroh) when the name tells no relay.
    #[arg(value_name = "HOST", required = true)]
    pub hosts: Vec<String>,
}

fn usage(why: String) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why)
}

/// A pin of `--addr`.
fn pin(text: &str) -> Result<(String, IpAddr), Failure> {
    let bad = || usage(format!("--addr {text:?}: give NAME=IP"));
    let (name, ip) = text.split_once('=').ok_or_else(bad)?;
    let ip = ip.trim_start_matches('[').trim_end_matches(']').parse().map_err(|_| bad())?;
    Ok((name.to_string(), ip))
}

/// The hosts and the options of `args`.
pub fn read(args: &Args) -> Result<(Vec<Host>, Options), Failure> {
    let hosts = args.hosts.iter().map(|h| conform::host(h).map_err(usage)).collect::<Result<Vec<_>, _>>()?;
    let pins = args.addrs.iter().map(|a| pin(a)).collect::<Result<Vec<_>, _>>()?;
    let trust = match &args.ca_file {
        Some(file) => {
            pod_tls::roots_from_bundle(file)
                .map_err(|e| Failure::new(Stage::Host, Class::Config, format!("--ca-file: {e}")))?;
            pod_tls::Trust::File(file.clone())
        }
        None => pod_tls::Trust::Default,
    };
    if let Some(target) = &args.target {
        let (host, port) =
            target.rsplit_once(':').ok_or_else(|| usage(format!("--target {target:?}: give HOST:PORT")))?;
        pod_core::names::check_host(host).map_err(|why| usage(format!("--target: {why}")))?;
        port.parse::<u16>().map_err(|_| usage(format!("--target {target:?}: the port is not a number")))?;
    }
    if args.timeout == 0 {
        return Err(usage("--timeout must be at least 1 second".into()));
    }
    let options = Options {
        resolve: Arc::new(pod_proxy::resolve::System::with_pins(pins)),
        trust,
        provider: Arc::new(pod_tls::crypto::ring_hybrid()),
        target: args.target.clone(),
        stun_port: args.stun_port,
        qad_port: args.qad_port,
        limit: Duration::from_secs(args.timeout),
    };
    Ok((hosts, options))
}

/// Run the checks and write the rows; the exit code is 0 when the hosts
/// conform.
pub async fn run(hosts: Vec<Host>, options: Options, json: bool) -> i32 {
    let report = conform::run(&hosts, &options).await;
    let text = if json { format!("{}\n", report.json()) } else { report.text() };
    let _ = std::io::Write::write_all(&mut std::io::stdout(), text.as_bytes());
    if report.good() { EXIT_OK } else { EXIT_FAILED }
}
