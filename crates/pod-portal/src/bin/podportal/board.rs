//! The status socket: the state of the server on the control API of
//! `pod-control`, the method that gives the listener to a new server, and the
//! question of `podportal status`.

use std::fmt::Write as _;
use std::path::Path;
#[cfg(unix)]
use std::sync::Arc;

use pod_core::{Class, Failure, Stage};
#[cfg(unix)]
use pod_portal::Portal;
use pod_portal::Status;

use super::replace;
#[cfg(unix)]
use super::replace::Handing;

/// The host of the control API: it answers `status`, `metrics` and the
/// method of [`replace`]. A signal stops the server, and no method does.
#[cfg(unix)]
struct Board {
    portal: Arc<Portal>,
    handing: Arc<Handing>,
}

#[cfg(unix)]
impl pod_control::Host for Board {
    fn status(&mut self, _: &mut pod_control::Context) -> pod_control::Outcome {
        let mut status = self.portal.status();
        // A supervisor that died is not the parent any more.
        status.started.supervisor = status.started.supervisor.filter(|pid| *pid == std::os::unix::process::parent_id());
        serde_json::to_value(status).map_err(|e| pod_control::Fault::new(pod_control::Code::Internal, e.to_string()))
    }

    fn metrics(&mut self, _: &mut pod_control::Context) -> Result<pod_control::Metrics, pod_control::Fault> {
        let status = self.portal.status();
        let mut metrics = pod_control::Metrics::default();
        metrics.counters.insert("opened_total".into(), status.opened_total);
        for (code, count) in status.refused {
            metrics.counters.insert(format!("refused_{code}_total"), count);
        }
        metrics.counters.insert("ahead_total".into(), status.ahead_total);
        metrics.gauges.insert("ahead".into(), i64::try_from(status.ahead).unwrap_or(i64::MAX));
        metrics.gauges.insert("away".into(), i64::try_from(status.away).unwrap_or(i64::MAX));
        metrics.counters.insert("queued_total".into(), status.queued_total);
        metrics.gauges.insert("queued".into(), i64::try_from(status.queued).unwrap_or(i64::MAX));
        metrics.counters.insert("accepts_failed_total".into(), status.accepts_failed);
        metrics.gauges.insert("open".into(), i64::try_from(status.open).unwrap_or(i64::MAX));
        metrics.gauges.insert("limit".into(), i64::try_from(status.limit).unwrap_or(i64::MAX));
        Ok(metrics)
    }

    fn reload(&mut self, _: &mut pod_control::Context) -> pod_control::Outcome {
        Err(pod_control::Fault::unknown_method())
    }

    fn drain(&mut self, _: pod_control::Drain, _: &mut pod_control::Context) -> pod_control::Outcome {
        Err(pod_control::Fault::unknown_method())
    }

    fn stop(&mut self, _: &mut pod_control::Context) -> pod_control::Outcome {
        Err(pod_control::Fault::unknown_method())
    }

    /// The method of [`replace`] is the only extra one.
    fn extra(&mut self, _: &str, params: &serde_json::Value, _: &mut pod_control::Context) -> pod_control::Outcome {
        self.handing.answer(params)
    }
}

/// Serve the status of `portal` and the pass of its listener at `path` until the value is dropped, which
/// removes the socket, unless another server took its place. The server that
/// starts last has the path: one that drains still holds its own socket.
#[cfg(unix)]
pub fn serve(path: &Path, portal: Arc<Portal>, handing: Arc<Handing>) -> Result<pod_control::unix::Server, Failure> {
    let mut settings = pod_control::Settings::new("podportal", env!("CARGO_PKG_VERSION"));
    settings.same_user = pod_control::Tier::Operate;
    let listener = take(path, settings.mode).map_err(|e| {
        Failure::caused(Stage::Host, Class::CantCreate, format!("making the status socket {}", path.display()), e)
    })?;
    let catalogue = pod_control::Catalogue::new(vec![replace::method()])
        .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "the methods of the status socket", e))?;
    let (server, incoming) = pod_control::unix::serve_listener(listener, path, settings, catalogue);
    std::thread::Builder::new()
        .name("status".into())
        .spawn(move || incoming.serve(&mut Board { portal, handing }))
        .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "starting the thread of the status", e))?;
    Ok(server)
}

/// This system has no Unix socket of a server.
#[cfg(not(unix))]
pub fn serve(
    _path: &Path,
    _portal: std::sync::Arc<pod_portal::Portal>,
    _handing: std::sync::Arc<replace::Handing>,
) -> Result<(), Failure> {
    Err(Failure::new(Stage::Host, Class::Unsupported, "this system has no status socket"))
}

/// A socket at `path` with `mode`, in the place of the socket that is there.
/// It is bound beside the path and renamed over it, so that a server answers
/// at the path at each moment. A path that is not a socket stays.
#[cfg(unix)]
fn take(path: &Path, mode: u32) -> std::io::Result<std::os::unix::net::UnixListener> {
    use std::io::{Error, ErrorKind};
    use std::os::unix::fs::FileTypeExt as _;
    match std::fs::symlink_metadata(path) {
        Ok(there) if !there.file_type().is_socket() => {
            return Err(Error::new(ErrorKind::AlreadyExists, "the path is not a socket"));
        }
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let name = path.file_name().ok_or_else(|| Error::new(ErrorKind::InvalidInput, "the path has no file name"))?;
    let beside = path.with_file_name(format!(".{}.{}", name.to_string_lossy(), std::process::id()));
    // A process with this id was killed before its rename.
    let _ = std::fs::remove_file(&beside);
    let listener = pod_core::files::bind_staged(&beside, mode)?;
    if let Err(e) = std::fs::rename(&beside, path) {
        let _ = std::fs::remove_file(&beside);
        return Err(e);
    }
    Ok(listener)
}

/// The state of the server at the socket `path`, as JSON or as text.
#[cfg(unix)]
pub fn ask(path: &Path, json: bool) -> Result<String, Failure> {
    let no_answer = |e: pod_control::Error| {
        // A socket that is not there is a server that does not run.
        let class = match e.class() {
            Class::Protocol => Class::Protocol,
            _ => Class::Unavailable,
        };
        Failure::caused(Stage::Host, class, format!("no server answers at {}", path.display()), e)
    };
    let mut client =
        pod_control::Client::connect_unix(path, pod_control::ClientSettings::default()).map_err(no_answer)?;
    let answer = client.status().map_err(no_answer)?;
    let status: Status = serde_json::from_value(answer)
        .map_err(|e| Failure::caused(Stage::Host, Class::Protocol, "the answer is not a status of podportal", e))?;
    Ok(if json { serde_json::to_string(&status).unwrap_or_default() + "\n" } else { shown(&status) })
}

/// This system has no Unix socket of a server.
#[cfg(not(unix))]
pub fn ask(_path: &Path, _json: bool) -> Result<String, Failure> {
    Err(Failure::new(Stage::Host, Class::Unavailable, "this system has no status socket"))
}

/// The status for a person: one line for the server, then one for each
/// target, each code with a refusal and each connection.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn shown(status: &Status) -> String {
    let mut out = String::new();
    let state = if status.draining { ", ends" } else { "" };
    let _ = writeln!(
        out,
        "podportal {} (pid {}) on {} since {}{state}",
        status.version, status.pid, status.listen, status.since
    );
    // The sessions of `away` have a line of their own and take no place.
    let here = status.open.saturating_sub(status.away);
    let _ = writeln!(out, "connections: {here} of {} open, {} opened", status.limit, status.opened_total);
    if status.queue_limit > 0 {
        let (queued, limit, total) = (status.queued, status.queue_limit, status.queued_total);
        let _ = writeln!(out, "queue: {queued} of {limit} wait, {total} waited");
    }
    if let Some(pid) = status.started.supervisor {
        let _ = writeln!(out, "supervisor: pid {pid}, {} servers before this one", status.started.starts_before);
    }
    if let Some(pid) = status.started.hung_ended {
        let _ = writeln!(out, "ended the old server {pid}, which hung");
    }
    if status.ahead_total > 0 {
        let (ahead, limit, total) = (status.ahead, status.ahead_limit, status.ahead_total);
        let _ = writeln!(out, "ahead: {ahead} of {limit} wait, {total} opened");
    }
    if status.resume_seconds > 0 {
        let _ = writeln!(out, "away: {} sessions wait, each one for {} s", status.away, status.resume_seconds);
    }
    for target in &status.targets {
        let _ = write!(out, "target {} ({}): {} open", target.name, target.kind, target.open);
        let _ = match (&target.last_error, &target.last_error_at) {
            (Some(code), Some(at)) => writeln!(out, ", last error {code} at {at}"),
            _ => writeln!(out),
        };
    }
    for (code, count) in status.refused.iter().filter(|(_, count)| **count > 0) {
        let _ = writeln!(out, "refused {code}: {count}");
    }
    if status.accepts_failed > 0 {
        let _ = writeln!(out, "accepts failed: {}", status.accepts_failed);
    }
    for c in &status.connections {
        let _ = writeln!(
            out,
            "connection {} to {} since {}: {} bytes in, {} bytes out, heard at {}",
            c.id, c.target, c.since, c.bytes_in, c.bytes_out, c.last_heard
        );
    }
    out
}
