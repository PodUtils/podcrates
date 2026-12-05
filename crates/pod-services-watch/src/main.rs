//! The runner of the watches: each `[[watch]]` of each service of
//! `pod-services` (or of the services that `--service` names), one line
//! for each, then a count. The workflow `services.yml` of podcrates runs it
//! each day.
//!
//!   pod-services-watch [--service ID]... [--kind KIND]... [--skip-kind KIND]...
//!                      [--file PATH]... [--no-answer-was PATH] [--no-answer-now PATH]
//!                      [--network LABEL]
//!
//! `--skip-kind` leaves out the watches of a kind: a run by hand of each
//! watch opens no second session with a relay on one day (`forward-url`).
//! `--file` lays a service file of the same schema over the built-in set
//! (a test of a new file before its commit). The proxy comes from the
//! variables of the environment (`HTTPS_PROXY`, `NO_PROXY`, ...), and
//! `GITHUB_TOKEN`, when set, goes to GitHub's API alone.
//!
//! `--network` names the network of the run (an operator's machine, a
//! runner of another kind); with none, the count names the public address
//! that a STUN server of the catalog maps. Each result holds for the
//! network of its host alone (PodUtils/podnet#803).
//!
//! `--no-answer-was` names the list of the watches with no answer of the
//! last scheduled run (call C153, `pod_services_watch::answer`); a missing
//! file is no state. With it, a watch with no answer that the list does not
//! name is the first one: its lines say `FAILED (first no answer)`, and it
//! does not fail the run. `--no-answer-now` writes the list of this run;
//! it needs `--no-answer-was`.
//! A run by hand gives neither, and each finding fails it.
//!
//! Exit 0: each watch holds, is skipped, or is the first with no answer.
//! Exit 1: a watch found a fact that moved or failed. Exit 2: a fault of
//! the command line or of a file.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pod_proxy::resolve::System;
use pod_proxy::{Dialer, Environment, ProxyChoice, Settings};
use pod_services::{Catalog, Date};
use pod_services_watch::Net;
use pod_services_watch::answer::State;
use pod_tls::{Context, Trust, Words};

/// The bound of one watch, the largest download in it too.
const WATCH_LIMIT: Duration = Duration::from_secs(900);

struct Options {
    services: Vec<String>,
    kinds: Vec<String>,
    skip_kinds: Vec<String>,
    files: Vec<String>,
    no_answer_was: Vec<String>,
    no_answer_now: Vec<String>,
    network: Vec<String>,
}

fn options() -> Result<Options, String> {
    let mut out = Options {
        services: Vec::new(),
        kinds: Vec::new(),
        skip_kinds: Vec::new(),
        files: Vec::new(),
        no_answer_was: Vec::new(),
        no_answer_now: Vec::new(),
        network: Vec::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let list = match arg.as_str() {
            "--service" => &mut out.services,
            "--kind" => &mut out.kinds,
            "--skip-kind" => &mut out.skip_kinds,
            "--file" => &mut out.files,
            "--no-answer-was" if out.no_answer_was.is_empty() => &mut out.no_answer_was,
            "--no-answer-now" if out.no_answer_now.is_empty() => &mut out.no_answer_now,
            "--network" if out.network.is_empty() => &mut out.network,
            "--no-answer-was" | "--no-answer-now" | "--network" => {
                return Err(format!("pod-services-watch: {arg} comes once"));
            }
            "-h" | "--help" => {
                return Err("usage: pod-services-watch [--service ID]... [--kind KIND]... [--skip-kind KIND]... \
                            [--file PATH]... [--no-answer-was PATH] [--no-answer-now PATH] [--network LABEL]"
                    .into());
            }
            other => return Err(format!("pod-services-watch: unknown argument {other:?}")),
        };
        list.push(args.next().ok_or_else(|| format!("pod-services-watch: {arg} takes a value"))?);
    }
    if !out.no_answer_now.is_empty() && out.no_answer_was.is_empty() {
        return Err("pod-services-watch: --no-answer-now needs --no-answer-was".into());
    }
    Ok(out)
}

/// The most bytes of the list of `--no-answer-was`.
const MOST_STATE: u64 = 1 << 20;

/// The most bytes of a service file of `--file`.
const MOST_SERVICE_FILE: u64 = 4 << 20;

/// The state of the last scheduled run from `path`: a missing file is no
/// state, so each watch with no answer is a first one.
fn last_state(path: &str) -> Result<State, String> {
    // One open with no wait: a FIFO at the path is refused, not waited on.
    match pod_core::files::read_public_text(std::path::Path::new(path), MOST_STATE) {
        Ok(text) => Ok(State::parse(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(format!("pod-services-watch: {path}: {e}")),
    }
}

/// Lay the service file `path` over `services`.
fn lay(services: &mut Catalog, path: &str) -> Result<(), String> {
    // One open with no wait: a FIFO at the path is refused, not waited on.
    let text =
        pod_core::files::read_public_text(std::path::Path::new(path), MOST_SERVICE_FILE).map_err(|e| e.to_string())?;
    services.lay(path, &text).map(drop).map_err(|e| e.to_string())
}

/// The day of the run, in UTC.
fn today() -> Date {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (y, m, d) = pod_core::clock::civil_from_days((secs / 86_400) as i64);
    Date::new(y as u16, m as u8, d as u8).unwrap_or_else(|| Date::new(1970, 1, 1).expect("a day"))
}

/// True when the host has a route for IPv6: the connect of a UDP socket
/// sends nothing, and fails with no route.
fn ipv6_route() -> bool {
    let probe = std::net::UdpSocket::bind("[::]:0");
    probe.and_then(|s| s.connect("[2001:4860:4860::8888]:53")).is_ok()
}

fn main() -> ExitCode {
    let options = match options() {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let mut services = Catalog::new();
    for path in &options.files {
        if let Err(why) = lay(&mut services, path) {
            eprintln!("pod-services-watch: {path}: {why}");
            return ExitCode::from(2);
        }
    }
    let mut state = match options.no_answer_was.first().map(|path| last_state(path)).transpose() {
        Ok(state) => state,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    for id in &options.services {
        if services.get(id).is_none() {
            eprintln!("pod-services-watch: no service has the id {id:?}");
            return ExitCode::from(2);
        }
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("pod-services-watch: the runtime: {e}");
            return ExitCode::from(2);
        }
    };
    let var = |name: &str| std::env::var_os(name);
    let settings = Settings::new("pod-services-watch", ProxyChoice::FromEnvironment(Environment::read(&var)));
    let provider = Arc::new(pod_tls::crypto::provider());
    let context = Arc::new(Context::new(provider, pod_tls::Settings::new(Words::new("pod-services-watch"))));
    let (mut holds, mut skipped, mut first, mut found) = (0, 0, 0, 0);
    let mut network = options.network.first().cloned().unwrap_or_default();
    runtime.block_on(async {
        let dialer = Dialer::new(settings, Arc::new(System::new()));
        let mut net = Net::new(context, Arc::new(dialer), Trust::Default, today());
        net.github_token = std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.trim().is_empty());
        net.ipv6 = ipv6_route();
        net.services = services.clone();
        if network.is_empty() {
            network = match pod_services_watch::public_address(net.services.of_kind("stun"), &net).await {
                Ok((address, by)) => format!("{address} (the address that {by} maps)"),
                Err(why) => format!("unknown ({why})"),
            };
        }
        for service in services.iter() {
            if !options.services.is_empty() && !options.services.iter().any(|id| id == service.id()) {
                continue;
            }
            for (index, watch) in service.watches().iter().enumerate() {
                let named = options.kinds.is_empty() || options.kinds.iter().any(|k| k == watch.kind());
                if !named || options.skip_kinds.iter().any(|k| k == watch.kind()) {
                    continue;
                }
                let mut report =
                    match tokio::time::timeout(WATCH_LIMIT, pod_services_watch::run(service, watch, &net)).await {
                        Ok(report) => report,
                        Err(_) => {
                            let outcome = pod_services_watch::Finding::failed(format!("no end within {WATCH_LIMIT:?}"));
                            pod_services_watch::Report::new(service, watch, outcome.into())
                        }
                    };
                let key = State::key(service.id(), watch.kind(), index);
                if let Some(state) = state.as_mut() {
                    state.note(key, &mut report);
                }
                for line in report.lines() {
                    println!("{line}");
                }
                match (report.holds(), report.outcome.skipped.is_some()) {
                    (true, true) => skipped += 1,
                    (true, false) => holds += 1,
                    (false, _) if report.is_first() => first += 1,
                    (false, _) => found += 1,
                }
            }
        }
    });
    if let (Some(path), Some(state)) = (options.no_answer_now.first(), &state)
        && let Err(e) = std::fs::write(path, state.text())
    {
        eprintln!("pod-services-watch: {path}: {e}");
        return ExitCode::from(2);
    }
    println!(
        "pod-services-watch: {holds} hold, {skipped} skipped, {first} first with no answer, {found} moved or failed; \
         network: {network}"
    );
    if found > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A FIFO with no writer at the path of `--no-answer-was` or of
    /// `--file` is refused at once, not waited on.
    #[test]
    fn a_fifo_at_a_file_of_the_command_line_is_refused_at_once() {
        let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-services-watch-fifo").unwrap();
        let fifo = dir.join("no-answer.txt");
        pod_testkit::fifo::make(&fifo);
        let at = fifo.to_str().unwrap().to_string();
        let err = pod_testkit::fifo::within(&fifo, move || last_state(&at).map(drop)).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
        let at = fifo.to_str().unwrap().to_string();
        let err = pod_testkit::fifo::within(&fifo, move || lay(&mut Catalog::new(), &at)).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
        assert!(last_state(dir.join("none").to_str().unwrap()).is_ok(), "a missing file is no state");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
