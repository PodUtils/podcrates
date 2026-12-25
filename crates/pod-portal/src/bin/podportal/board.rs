//! The status socket: the control API of `pod-control` with its read tier
//! alone, and the question of `podportal status`.

use std::fmt::Write as _;
use std::path::Path;
#[cfg(unix)]
use std::sync::Arc;

use pod_core::{Class, Failure, Stage};
#[cfg(unix)]
use pod_portal::Portal;
use pod_portal::Status;

/// The host of the control API: it answers `status`. The tier of the socket
/// is `read`, so the methods that change a program are not there.
#[cfg(unix)]
struct Board(Arc<Portal>);

#[cfg(unix)]
impl pod_control::Host for Board {
    fn status(&mut self, _: &mut pod_control::Context) -> pod_control::Outcome {
        serde_json::to_value(self.0.status())
            .map_err(|e| pod_control::Fault::new(pod_control::Code::Internal, e.to_string()))
    }

    fn metrics(&mut self, _: &mut pod_control::Context) -> Result<pod_control::Metrics, pod_control::Fault> {
        let status = self.0.status();
        let mut metrics = pod_control::Metrics::default();
        metrics.counters.insert("opened_total".into(), status.opened_total);
        for (code, count) in status.refused {
            metrics.counters.insert(format!("refused_{code}_total"), count);
        }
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
}

/// Serve the status of `portal` at `path` until the value is dropped, which
/// removes the socket.
#[cfg(unix)]
pub fn serve(path: &Path, portal: Arc<Portal>) -> Result<pod_control::unix::Server, Failure> {
    let mut settings = pod_control::Settings::new("podportal", env!("CARGO_PKG_VERSION"));
    settings.same_user = pod_control::Tier::Read;
    let (server, incoming) = pod_control::unix::serve(path, settings, pod_control::Catalogue::core()).map_err(|e| {
        let class = if e.kind() == std::io::ErrorKind::AddrInUse { Class::TempFail } else { Class::CantCreate };
        Failure::caused(Stage::Host, class, format!("binding the status socket {}", path.display()), e)
    })?;
    std::thread::Builder::new()
        .name("status".into())
        .spawn(move || incoming.serve(&mut Board(portal)))
        .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "starting the thread of the status", e))?;
    Ok(server)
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
    let _ = writeln!(out, "connections: {} of {} open, {} opened", status.open, status.limit, status.opened_total);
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
    for c in &status.connections {
        let _ = writeln!(
            out,
            "connection {} to {} since {}: {} bytes in, {} bytes out, heard at {}",
            c.id, c.target, c.since, c.bytes_in, c.bytes_out, c.last_heard
        );
    }
    out
}
