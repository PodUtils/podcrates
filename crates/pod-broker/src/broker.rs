//! The broker: its settings, its jobs, its way out and its audit, and the
//! listeners of the jobs.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Dial, Failure, Resolve};
use tokio::net::TcpListener;

use crate::audit::{Audit, Counted, Counts, Line, Tracing};
use crate::deny::DenyList;
use crate::jobs::{JobInfo, Jobs, Load, MAX_TTL};
use crate::tunnel::{Splice, TunnelEnd};

/// The settings of a broker, which the host fills once.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The deny list of the host ([`DenyList::read`] of its deny file).
    pub deny: DenyList,
    /// The addresses of the host: a job reaches none of them.
    pub host_addresses: Vec<IpAddr>,
    /// The longest wait for the head of a request.
    pub head_timeout: Duration,
    /// The longest wait for the one resolve of a name.
    pub resolve_timeout: Duration,
    /// The longest wait for the connection to the far end (502, 504).
    pub connect_timeout: Duration,
    /// The longest TTL of a job.
    pub max_ttl: Duration,
    /// The upstream proxy takes names only: the broker sends the checked
    /// name of a target, not its checked address (T-161, [`crate::names`]).
    pub names_upstream: bool,
    /// The name that [`Broker::check_upstream`] sends: one that resolves to
    /// a non-public address.
    pub canary: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            deny: DenyList::new(),
            host_addresses: Vec::new(),
            head_timeout: Duration::from_secs(30),
            resolve_timeout: Duration::from_secs(10),
            connect_timeout: pod_core::backoff::CONNECT_TIMEOUT,
            max_ttl: MAX_TTL,
            names_upstream: false,
            canary: crate::names::CANARY.to_string(),
        }
    }
}

/// The egress broker of the jobs of one host.
pub struct Broker {
    pub(crate) settings: Settings,
    /// The fixed denies, the addresses of the host and its deny file, in
    /// this order.
    pub(crate) denies: [DenyList; 3],
    pub(crate) jobs: Arc<Jobs>,
    pub(crate) resolve: Arc<dyn Resolve>,
    pub(crate) dial: Arc<dyn Dial>,
    pub(crate) audit: Arc<dyn Audit>,
    pub(crate) counts: Counts,
    pub(crate) end: Arc<dyn TunnelEnd>,
    /// The sockets of the boxes (T-1665): none until
    /// [`Broker::with_boxes`].
    #[cfg(unix)]
    pub(crate) box_settings: Option<crate::boxes::BoxSettings>,
    #[cfg(unix)]
    pub(crate) boxes: crate::boxes::Boxes,
}

impl std::fmt::Debug for Broker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Broker")
            .field("settings", &self.settings)
            .field("resolve", &self.resolve.label())
            .field("dial", &self.dial.label())
            .finish_non_exhaustive()
    }
}

impl Broker {
    /// A broker that resolves each name once with `resolve` and dials each
    /// checked address with `dial` (the upstream chain: [`upstream`]). The
    /// audit goes to `tracing` until [`Broker::with_audit`].
    pub fn new(settings: Settings, resolve: Arc<dyn Resolve>, dial: Arc<dyn Dial>) -> Broker {
        let denies = [DenyList::fixed(), DenyList::host_addresses(&settings.host_addresses), settings.deny.clone()];
        let counts = Counts::default();
        Broker {
            jobs: Jobs::new(settings.max_ttl),
            settings,
            denies,
            resolve,
            dial,
            audit: Arc::new(Counted { inner: Arc::new(Tracing), counts: counts.clone() }),
            counts,
            end: Arc::new(Splice),
            #[cfg(unix)]
            box_settings: None,
            #[cfg(unix)]
            boxes: crate::boxes::Boxes::default(),
        }
    }

    /// The sink of the audit lines. The broker also counts each line for
    /// [`Broker::counts`].
    pub fn with_audit(mut self, audit: Arc<dyn Audit>) -> Broker {
        self.audit = Arc::new(Counted { inner: audit, counts: self.counts.clone() });
        self
    }

    /// The count of each kind of audit line so far: `connection_allow`,
    /// `connection_deny`, `job_load`, `job_load_failed`, `job_drop` and the
    /// other events, by the rule of the `metrics` of the control.
    pub fn counts(&self) -> std::collections::BTreeMap<String, u64> {
        self.counts.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The end of each allowed tunnel in place of [`Splice`] (T-100: the TLS
    /// end).
    pub fn with_tunnel_end(mut self, end: Arc<dyn TunnelEnd>) -> Broker {
        self.end = end;
        self
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Load a job, in place of a job of the same id (whose connections end).
    /// A bad job id, token, TTL or policy is a failure of the class `Usage`.
    pub fn load(&self, load: Load) -> Result<JobInfo, Failure> {
        let (job, ttl) = (load.job.clone(), load.ttl);
        match self.jobs.load(load, self.end.reads_requests()) {
            Ok((compiled, vault)) => {
                let flagged = compiled.flagged().to_vec();
                let mut line = Line::new(if flagged.is_empty() { "info" } else { "warn" }, "broker.job.load");
                line.set("job", job.as_str()).set("mode", compiled.mode().word()).set("rules", compiled.rules());
                line.set("ttl_s", ttl.as_secs());
                if !flagged.is_empty() {
                    line.set("flagged", flagged.join(" "));
                }
                let credentials = compiled.credentials();
                if !credentials.is_empty() {
                    let names: Vec<&str> = credentials.iter().map(|c| c.secret.as_str()).collect();
                    line.set("credentials", names.join(" "));
                }
                line.set("ca", vault.is_some());
                self.audit.line(&line);
                let ca_pem = vault.map(|v| v.ca().pem().to_string());
                Ok(JobInfo {
                    job,
                    mode: compiled.mode(),
                    rules: compiled.rules(),
                    flagged,
                    expires_in: ttl,
                    open: 0,
                    ca_pem,
                })
            }
            Err(e) => {
                let mut line = Line::new("warn", "broker.job.load");
                if crate::jobs::check_job_id(&job).is_ok() {
                    line.set("job", job.as_str());
                }
                line.failed(e.stage, e.class);
                self.audit.line(&line);
                Err(e)
            }
        }
    }

    /// End the job `job`: each of its connections ends and its state is
    /// gone. Whether the job was there.
    pub fn drop_job(&self, job: &str) -> bool {
        let dropped = self.jobs.drop_job(job);
        if crate::jobs::check_job_id(job).is_ok() {
            let mut line = Line::new("info", "broker.job.drop");
            line.set("job", job).set("dropped", dropped);
            self.audit.line(&line);
        }
        dropped
    }

    /// Each job, by id.
    pub fn list(&self) -> Vec<JobInfo> {
        self.jobs.list()
    }

    /// The certificate of the CA of the job `job` as PEM, when its tunnels
    /// have a TLS end.
    pub fn ca_pem(&self, job: &str) -> Option<String> {
        self.jobs.lease_of(job).and_then(|lease| lease.vault.as_ref().map(|v| v.ca().pem().to_string()))
    }

    /// Serve the jobs on `listener` (a TCP address on loopback that the host
    /// gives), one task for each connection, until the listener fails.
    pub async fn serve_tcp(self: Arc<Self>, listener: TcpListener) -> std::io::Result<()> {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let _ = stream.set_nodelay(true);
                    let broker = self.clone();
                    tokio::spawn(async move { broker.handle(Box::new(stream)).await });
                }
                Err(e) if passing(&e) => tracing::debug!(error = %e, "an accept failed"),
                Err(e) => return Err(e),
            }
        }
    }

    /// Serve the jobs on the Unix socket `listener` ([`bind_unix`]).
    #[cfg(unix)]
    pub async fn serve_unix(self: Arc<Self>, listener: tokio::net::UnixListener) -> std::io::Result<()> {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let broker = self.clone();
                    tokio::spawn(async move { broker.handle(Box::new(stream)).await });
                }
                Err(e) if passing(&e) => tracing::debug!(error = %e, "an accept failed"),
                Err(e) => return Err(e),
            }
        }
    }
}

impl Broker {
    /// Serve the job `job` alone on `listener` (a Unix socket of one unit):
    /// each connection is the job's, with no token
    /// ([`Broker::handle_bound`]). A reload of the job keeps the listener;
    /// a drop or the TTL ends it, with each of its connections. A job that
    /// is not loaded is refused at once (`NotFound`).
    #[cfg(unix)]
    pub async fn serve_unix_job(
        self: Arc<Self>,
        job: String,
        listener: tokio::net::UnixListener,
    ) -> std::io::Result<()> {
        let job = self.bound_job(job)?;
        let gone = job_gone(self.jobs.clone(), job.clone());
        tokio::pin!(gone);
        loop {
            tokio::select! {
                () = &mut gone => {
                    self.listener_ended(&job);
                    return Ok(());
                }
                accepted = listener.accept() => match accepted {
                    Ok((stream, _)) => self.spawn_bound(Box::new(stream), &job),
                    Err(e) if passing(&e) => tracing::debug!(error = %e, "an accept failed"),
                    Err(e) => return Err(e),
                },
            }
        }
    }

    /// [`Broker::serve_unix_job`] on a TCP address on loopback.
    pub async fn serve_tcp_job(self: Arc<Self>, job: String, listener: TcpListener) -> std::io::Result<()> {
        let job = self.bound_job(job)?;
        let gone = job_gone(self.jobs.clone(), job.clone());
        tokio::pin!(gone);
        loop {
            tokio::select! {
                () = &mut gone => {
                    self.listener_ended(&job);
                    return Ok(());
                }
                accepted = listener.accept() => match accepted {
                    Ok((stream, _)) => {
                        let _ = stream.set_nodelay(true);
                        self.spawn_bound(Box::new(stream), &job);
                    }
                    Err(e) if passing(&e) => tracing::debug!(error = %e, "an accept failed"),
                    Err(e) => return Err(e),
                },
            }
        }
    }

    fn bound_job(&self, job: String) -> std::io::Result<String> {
        match self.jobs.watch(&job) {
            Some(_) => Ok(job),
            None => Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no such job: load it before its listener")),
        }
    }

    fn spawn_bound(self: &Arc<Self>, io: pod_core::BoxedIo, job: &str) {
        let (broker, job) = (self.clone(), job.to_string());
        tokio::spawn(async move { broker.handle_bound(io, &job).await });
    }

    fn listener_ended(&self, job: &str) {
        let mut line = Line::new("info", "broker.listener.end");
        line.set("job", job);
        self.audit.line(&line);
    }
}

/// Wait until the job `job` is gone: a drop or the TTL. A reload of the
/// same id ends the old entry and keeps the job.
async fn job_gone(jobs: Arc<Jobs>, job: String) {
    while let Some((mut stop, expires)) = jobs.watch(&job) {
        tokio::select! {
            _ = stop.wait_for(|s| *s) => {}
            () = tokio::time::sleep_until(expires) => {}
        }
    }
}

/// An error of one accept that leaves the listener usable.
fn passing(e: &std::io::Error) -> bool {
    use std::io::ErrorKind as K;
    matches!(e.kind(), K::ConnectionAborted | K::ConnectionReset | K::Interrupted | K::WouldBlock)
}

/// The way out of a broker: through `proxy` (an HTTP CONNECT or a SOCKS5
/// proxy of `pod-proxy`), or direct with no proxy. The broker gives it the
/// checked address, never a name; `resolve` resolves the name of the proxy
/// only. `app` names the program in the words of a refusal.
pub fn upstream(app: &str, proxy: Option<pod_proxy::Proxy>, resolve: Arc<dyn Resolve>) -> Arc<dyn Dial> {
    let choice = match proxy {
        Some(proxy) => pod_proxy::ProxyChoice::Via(proxy),
        None => pod_proxy::ProxyChoice::Direct,
    };
    Arc::new(pod_proxy::Dialer::new(pod_proxy::Settings::new(app, choice), resolve))
}

/// Bind a Unix socket at `path` with the mode `mode` for the jobs (0600 for
/// a socket of one unit, 0660 for a group). A socket that is there already
/// is taken away first; another kind of file is an error. The socket has
/// `mode` from the first instant that the path holds it: it is bound in a
/// directory of mode 0700 beside the path and moves there by `link(2)`
/// (T-196), so a shared directory gives no window to another user. Call it
/// inside a runtime of tokio.
#[cfg(unix)]
pub fn bind_unix(path: &std::path::Path, mode: u32) -> std::io::Result<tokio::net::UnixListener> {
    use std::os::unix::fs::FileTypeExt;
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() => std::fs::remove_file(path)?,
        Ok(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("{} is there and is not a socket", path.display()),
            ));
        }
        Err(_) => {}
    }
    let listener = pod_core::files::bind_staged(path, mode)?;
    listener.set_nonblocking(true)?;
    tokio::net::UnixListener::from_std(listener)
}
