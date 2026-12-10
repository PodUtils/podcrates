//! `podrelay serve`: the daemon from its flags.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::entropy::OsEntropy;
use pod_core::{Class, Event, Events, Failure, Stage};
use pod_derp::server::feed::{ASK_WAIT, Answer, MOST, STALE};
use pod_derp::server::feed_task::{FeedTask, Fetch};
use pod_derp::server::{Admission, DerpServer, Feed};
use pod_iroh::serve::{Gate, Relay};
use pod_relay_core::ssh::ranges::Range;
use pod_relay_serve::ssh::{Egress, Meet, Ssh, meet};
use pod_relay_serve::{Budget, Daemon, Limits, Roads, udp};
use pod_tls::server::{ACME_TLS_1, HTTP1, Served};
use tokio::net::TcpListener;

use super::args::{self, DERP_TOKEN, FORWARD_SECRET, Flags, IROH_SECRET, TLS_KEY};
use super::way::{Vars, Way};
use super::{certs, cover, door, kept, list, mint, resumes};

/// The whole wait of a planned stop for the sockets to end.
const STOP_WAIT: Duration = Duration::from_millis(pod_relay_core::stop::WAIT_MS);

fn config(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Config, why.into())
}

fn usage(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why.into())
}

fn unavailable(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Unavailable, why.into())
}

/// The lines of the daemon on the error output.
fn events() -> Arc<dyn Events> {
    Arc::new(|event: Event| eprintln!("podrelay: {event}"))
}

/// Serve until a signal to stop: `Ok` at the signal.
pub async fn serve(flags: Flags) -> Result<(), Failure> {
    // SIGHUP is taken first, so that none, also one before a harness learns
    // the port, ends the daemon.
    let hangups = certs::Hangups::take();
    let events = events();
    let provider = Arc::new(pod_tls::crypto::ring_hybrid());
    let names = pod_acme::Names::new(&flags.names).map_err(|why| Failure::new(Stage::Host, Class::Usage, why))?;
    let served = Served::new(None);
    // The proxy variables, read once: the forward road and the daemon's own
    // fetches take the same words.
    let vars = Vars::read(|name| std::env::var(name).ok());
    ca_file_used(&flags)?;
    let way = Way::of(&vars, flags.ca_file.as_deref(), provider.clone())?;
    if let Some(words) = &way.shown {
        events.event(Event::info("relay.up", format!("the daemon: {words}")));
    }
    let mut acme = None;
    let source = if let Some(cert) = &flags.cert {
        let key = args::secret_path(&flags.key, TLS_KEY).ok_or_else(|| config("--cert needs --key"))?;
        let mut files = certs::Files::new(cert.clone(), key);
        let (pair, leaf) = files.load().map_err(config)?;
        let given = format!("--cert {}", cert.display());
        cover::hygiene(&given, Some(&leaf), &flags.names, flags.cover.is_some())?;
        served.set(pair);
        certs::Source::Files(files)
    } else if flags.acme {
        let http =
            pod_acme::client::Http { client: way.client.clone(), trust: way.trust.clone(), timeout: pod_acme::REQUEST };
        let client = pod_acme::Acme::new(
            names.clone(),
            flags.acme_ca.as_deref(),
            http,
            std::slice::from_ref(&flags.acme_dir),
            events.clone(),
        )
        .map_err(|e| config(e.to_string()))?;
        let held = client.held(pod_acme::order::now_secs()).map_err(config)?;
        let leaf = held.map(|(pair, leaf)| {
            served.set(pair);
            leaf
        });
        cover::hygiene("--acme", leaf.as_ref(), &flags.names, flags.cover.is_some())?;
        acme = Some(tokio::spawn(pod_acme::keep(client.clone(), served.clone(), leaf)));
        certs::Source::Acme(client)
    } else {
        return Err(Failure::new(Stage::Host, Class::Usage, "give --cert and --key, or --acme".to_string()));
    };
    let pair = certs::Kept { source, served: served.clone(), names: flags.names.clone(), cover: flags.cover.is_some() };
    // HTTP/2 first, where it is on: a client that offers it takes it.
    let alpn: &[&[u8]] =
        if flags.no_http2 { &[HTTP1, ACME_TLS_1] } else { &[pod_relay_core::http2::ALPN, HTTP1, ACME_TLS_1] };
    let acceptor =
        pod_tls::server::acceptor_for(provider.clone(), served.clone(), alpn).map_err(|e| config(e.to_string()))?;
    // The cover of the ssh road, and the owner's socket of its documents.
    let ssh_on = args::secret_path(&flags.forward_secret, FORWARD_SECRET).is_some();
    let iroh_on = flags.iroh_open || args::secret_path(&flags.iroh_secret, IROH_SECRET).is_some();
    let derp_on = flags.derp_open || flags.derp_keys.is_some() || flags.derp_keys_url.is_some();
    cover::check(&flags, ssh_on, iroh_on || derp_on)?;
    let covered = cover::open(&flags, cover::applies(&flags, ssh_on, iroh_on || derp_on))?;
    if covered.is_none() {
        events.event(Event::info("relay.up", cover::absent(&flags).to_string()));
    }
    let roads = roads(&flags, &way, &vars, covered.as_ref().map(|(cover, _)| cover.clone()), events.clone())?;
    // Whom the ssh road mints for: a list is read, or fetched, before the
    // daemon takes a connection.
    if let Some(ssh) = &roads.ssh {
        let told = events.clone();
        let say: Arc<dyn Fn(&str) + Send + Sync> =
            Arc::new(move |line: &str| told.event(Event::info(pod_relay_serve::ssh::EVENT, line.to_string())));
        let whom = mint::first(&ssh.mint, say).await?;
        events.event(Event::info("relay.up", format!("the ssh road mints for {whom}")));
    }
    let per_address = flags.max_connections_per_address;
    let budget = Budget::new(Limits { connections: flags.max_connections, per_address, memory: flags.ceiling() });
    let daemon = Daemon::new(roads, budget, acceptor, events.clone());

    let bind = |addr: std::net::SocketAddr| async move {
        TcpListener::bind(addr).await.map_err(|e| unavailable(format!("TCP {addr}: {e}")))
    };
    let https = bind(flags.https).await?;
    // The bound address: --https ADDR:0 takes a port of the system.
    let at = https.local_addr().map_err(|e| unavailable(format!("TCP {}: {e}", flags.https)))?;
    // Version 3 of iroh binds the URL that a client dialed: the names of
    // the certificate on the TLS port.
    if let Some(relay) = &daemon.roads().iroh {
        relay.set_urls(pod_iroh::serve::urls_of(&flags.names, at.port()));
    }
    // A harness learns the port of --https ADDR:0 from this file.
    if let Some(file) = &flags.port_file {
        std::fs::write(file, at.port().to_string())
            .map_err(|e| config(format!("--port-file {}: {}", file.display(), pod_core::text::io_words(&e))))?;
    }
    let plain = match flags.http.0 {
        Some(addr) => Some(bind(addr).await?),
        None => None,
    };
    let udp_bind = |addr: std::net::SocketAddr| {
        std::net::UdpSocket::bind(addr).map_err(|e| unavailable(format!("UDP {addr}: {e}")))
    };
    let _stun = match flags.stun.0 {
        Some(addr) => Some(udp::stun(udp_bind(addr)?, Default::default()).map_err(unavailable)?),
        None => None,
    };
    let _qad = match flags.qad.0 {
        Some(addr) => {
            Some(udp::quic(udp_bind(addr)?, served.clone(), provider, Default::default()).await.map_err(unavailable)?)
        }
        None => None,
    };
    let names = flags.names.join(", ");
    events.event(Event::info("relay.up", format!("serving {names} on {at}")));
    let plain_task = plain.map(|listener| tokio::spawn(daemon.clone().serve_plain(listener)));
    // The owner's socket of the documents, held until the end: its file goes
    // with it.
    #[cfg_attr(not(unix), allow(unused_mut, unused_variables))]
    let mut control = covered.map(|(cover, control)| {
        events.event(Event::info("relay.up", cover::shown(&cover, control.as_ref())));
        control
    });
    #[cfg(unix)]
    let local_task = control
        .as_mut()
        .and_then(|control| control.as_mut())
        .and_then(|control| control.take())
        .map(|listener| tokio::spawn(daemon.clone().serve_local(listener)));
    // No Unix socket here: `Control::bind` refused the flag already.
    #[cfg(not(unix))]
    let local_task: Option<tokio::task::JoinHandle<()>> = None;
    let tls_task = tokio::spawn(daemon.clone().serve_tls(https));
    // The counts of each key into their file, each 2 s while one moved.
    let counted = daemon.roads().ssh.clone().filter(|_| flags.kept.quota.is_some() || flags.kept.usage.is_some());
    let counts_task = counted.as_ref().map(|ssh| tokio::spawn(kept::keep(ssh.usage.clone(), flags.kept.usage.clone())));
    // The pair, read again at SIGHUP and when a file of it changed.
    let certs_task = Some(tokio::spawn(certs::keep(pair, hangups, certs::WATCH, events.clone())));
    let ended = tokio::select! {
        _ = stop() => Ok(()),
        Some(Ok(failed)) = async { match acme { Some(task) => Some(task.await), None => None } } => {
            Err(unavailable(failed.to_string()))
        }
    };
    tls_task.abort();
    for task in [plain_task, local_task, counts_task, certs_task].into_iter().flatten() {
        task.abort();
    }
    // A planned stop: each session hears 1012, which its client tells apart
    // from a lost link.
    if !daemon.stop(STOP_WAIT).await {
        events.event(Event::warn(
            pod_relay_serve::event::STOP,
            "a session did not end within the wait of the stop".to_string(),
        ));
    }
    if let Some(ssh) = counted {
        kept::last(&ssh.usage, flags.kept.usage.as_deref());
    }
    ended
}

/// The roads that the flags turn on.
fn roads(
    flags: &Flags,
    way: &Way,
    vars: &Vars,
    covered: Option<Arc<pod_relay_serve::ssh::cover::Cover>>,
    events: Arc<dyn Events>,
) -> Result<Roads, Failure> {
    // The documents name the UDP ports that the start binds.
    let mut roads = Roads {
        stun_port: flags.stun.0.map(|at| at.port()),
        qad_port: flags.qad.0.map(|at| at.port()),
        ..Roads::default()
    };
    let iroh = args::secret_path(&flags.iroh_secret, IROH_SECRET);
    let iroh_secrets = match &iroh {
        Some(file) => args::read_secrets(file).map_err(config)?,
        None => Vec::new(),
    };
    let iroh_gate = if !iroh_secrets.is_empty() {
        Some(Gate::tokens(iroh_secrets.clone()))
    } else {
        flags.iroh_open.then(Gate::anyone)
    };
    let admission = if let Some(file) = &flags.derp_keys {
        Some(Admission::File(file.clone()))
    } else if let Some(url) = &flags.derp_keys_url {
        let token = args::secret_path(&flags.derp_keys_token, DERP_TOKEN)
            .ok_or_else(|| config("--derp-keys-url needs --derp-keys-token"))?;
        let host = url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or_default().to_string();
        let feed = Arc::new(Mutex::new(Feed::new(host, STALE)));
        let file = flags.derp_keys_copy.clone();
        let fetch = fetch(way.client.clone(), way.trust.clone(), url);
        let task = FeedTask { feed: feed.clone(), file: file.clone(), token, fetch };
        task.spawn(events.clone());
        roads.derp_feed = Some((feed, file.clone()));
        Some(Admission::Fetched { file, stale: STALE })
    } else {
        flags.derp_open.then_some(Admission::Open)
    };
    if let Some(admission) = admission {
        let secret = pod_derp::Secret::random(&mut OsEntropy).map_err(|e| unavailable(e.to_string()))?;
        roads.derp = Some(DerpServer::new(secret, admission, events.clone(), Box::new(OsEntropy)));
    }
    // The owner's balancers, whose PROXY header names each client.
    roads.proxy_protocol = door::balancers_of(flags.proxy_protocol.as_deref()).map_err(usage)?;
    let ssh_on = args::secret_path(&flags.forward_secret, FORWARD_SECRET);
    // The hook of access of iroh's relay, where the ssh road mints for keys.
    let mut door = None;
    if ssh_on.is_none() && !flags.deployments.is_empty() {
        return Err(usage("--deployment goes with --forward-secret: the ssh road signs the list"));
    }
    if ssh_on.is_none() && flags.sshd.is_some() {
        return Err(usage("--sshd goes with --forward-secret: the ssh road takes an SSH client"));
    }
    if ssh_on.is_none()
        && let Some(name) = flags.session.given().or(flags.kept.given())
    {
        return Err(usage(format!("--{name} goes with --forward-secret: it is a setting of the ssh road")));
    }
    if let Some(file) = ssh_on {
        let forward = args::read_secrets(&file).map_err(config)?;
        let mut ssh =
            Ssh::new(forward, events.clone()).ok_or_else(|| unavailable("this host gives no random bytes"))?;
        // A mint at a name of the iroh relay gives its scope.
        ssh.iroh = iroh_secrets;
        let lists = mint::Lists::of(&flags.mint, flags.list_ttl, flags.list_stale)?;
        ssh.mint = mint::mint_of(&flags.mint, lists, flags.net.as_deref(), way)?;
        ssh.policy.private = flags.allow_private;
        ssh.cleartext = !flags.no_cleartext;
        ssh.sshd = door::sshd_of(flags.sshd.as_deref()).map_err(usage)?;
        ssh.cover = covered;
        for word in &flags.routes {
            ssh.policy.ranges.push(Range::strict(word).map_err(|why| config(format!("--route {word}: {why}")))?);
        }
        // The targets through the proxy that this host's variables name, as
        // each client of PodUtils reaches its relay.
        let proxy = Egress::from_vars(|name| vars.get(name));
        ssh.egress = proxy.map_err(|why| config(format!("the proxy of this host: {why}")))?;
        let (deadline, budget, host) =
            (flags.resume_deadline.as_deref(), flags.resume_budget.as_deref(), flags.resume_host.as_deref());
        let (resumes, resumed) = resumes::of(deadline, budget, host).map_err(usage)?;
        ssh.resumes = resumes.told(events.clone());
        ssh.limits = flags.session.limits();
        // The pairs of the reverse road in their file, the counts of each
        // key, and the names that go to the nodes of pairs.
        let mut held = flags.session.shown();
        if let Some(file) = &flags.kept.pairs {
            let (pairs, words) = kept::pairs(file)?;
            ssh.pairs = Arc::new(pairs);
            held.push_str(&words);
        }
        let (counts, words) = kept::counts(&flags.kept, &ssh.mint, &events)?;
        ssh.usage = counts;
        held.push_str(&words);
        let (published, words) = kept::published(&flags.kept.publish, &flags.names)?;
        ssh.published = published;
        held.push_str(&words);
        // What `/relays.json` names: the meeting points; the daemon gives
        // the caps of its budget.
        ssh.meet = Meet { iroh: iroh_gate.is_some(), derp: roads.derp.clone() };
        // iroh's relay admits the endpoints whose keys the mint admits.
        door = meet::door(ssh.mint.clone(), events.clone());
        if door.is_some() && iroh_gate.is_some() {
            let whom = ssh.mint.word();
            events.event(Event::info("relay.up", format!("the iroh road admits the endpoints of --mint {whom}")));
        }
        // The list of deployments that `/relays.json` carries, signed.
        if let Some((signer, words)) = list::install(&flags.deployments, &flags.list_key)? {
            ssh.signed = Some(signer);
            events.event(Event::info("relay.up", format!("the ssh road{words}")));
        }
        let through = ssh.egress.shown().map(|words| format!(", {words}")).unwrap_or_default();
        let sshd = door::sshd_shown(ssh.sshd, &ssh.egress);
        // The words of the egress, of the sessions and of the sshd, where a
        // variable or a flag gave them.
        if !through.is_empty() || !resumed.is_empty() || !sshd.is_empty() || !held.is_empty() {
            events.event(Event::info("relay.up", format!("the forward road{through}{resumed}{sshd}{held}")));
        }
        roads.ssh = Some(Arc::new(ssh));
    }
    // The start sets the URLs of version 3 once the TLS port is bound.
    if let Some(gate) = iroh_gate {
        roads.iroh = Some(match door {
            Some(door) => Relay::with(gate, None, Arc::new(door)),
            None => Relay::new(gate),
        });
    }
    Ok(roads)
}

/// The fetch of the list of DERP keys: GET with the feed's headers, no
/// redirect, [`MOST`] bytes at most, within [`ASK_WAIT`].
fn fetch(client: pod_proxy::Client, trust: pod_tls::Trust, url: &str) -> Fetch {
    let url = url.to_string();
    Arc::new(move |headers| {
        let (client, url, trust) = (client.clone(), url.clone(), trust.clone());
        Box::pin(async move {
            let mut request =
                pod_proxy::client::Request::new("GET", url).timeout(ASK_WAIT).trust(trust).max_body(MOST).redirects(0);
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let answer = client.send(request).await.map_err(|e| e.chain())?;
            Ok(Answer { status: answer.status, reason: answer.reason, headers: answer.headers, body: answer.body })
        })
    })
}

/// `--ca-file` is the trust of a fetch: with no fetch to trust, it is a
/// usage error (64), as podssh's role refuses it.
pub fn ca_file_used(flags: &Flags) -> Result<(), Failure> {
    let fetched = flags.acme || flags.derp_keys_url.is_some() || mint::named(&flags.mint);
    if flags.ca_file.is_some() && !fetched {
        return Err(usage(
            "--ca-file goes with serve only beside --acme, as the trust of the ACME directory, or beside --mint \
             keys:https://... or --derp-keys-url, as the trust of the list",
        ));
    }
    Ok(())
}

/// A signal to stop: SIGTERM of systemd, or SIGINT.
async fn stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = term.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
