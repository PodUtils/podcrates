//! A service directory of s6 (`servicedir.html` of s6), which is also the
//! definition of a longrun of s6-rc (`s6-rc-compile.html`): `type`, `run`,
//! `finish`, `timeout-finish` and `timeout-kill`. `run` changes to the
//! account with `s6-setuidgid` and runs the program; `s6-supervise` starts
//! it again after each end, after `finish`.
//!
//! `finish` takes the exit code of `run` as `$1` (256 after a signal).
//! After 64 or 78, and after 0 when the unit restarts after a failure alone,
//! it exits 125, which `s6-supervise` reads as a permanent failure: no start
//! again. Else it waits for the delay; `timeout-finish` lets it wait (the
//! default limit of `finish` is 5 seconds). `timeout-kill` is the time of a
//! stop in milliseconds, then SIGKILL; with no limit there is no file.
//!
//! s6 has no file of variables and no state directory: a unit with one is
//! refused. The order after the network is a name of the host in
//! `dependencies.d`, which the caller adds.

use pod_core::Failure;

use crate::model::{Unit, UnitFile};
use crate::svdir::{account, finish_script, run_script};

/// The mode of `run` and `finish`.
pub const MODE: u32 = 0o755;

/// The mode of a file of data (`type`, `timeout-kill`).
pub const DATA_MODE: u32 = 0o644;

/// The files of the service directory `NAME`, after the checks of
/// [`Unit::check`].
pub fn files(unit: &Unit) -> Result<Vec<UnitFile>, Failure> {
    let user = account(unit, "s6")?;
    let run = run_script(unit, "s6", &["s6-setuidgid", user])?;
    let finish = finish_script(unit, "s6-supervise gives the exit code of run as $1, 256 after a signal.", "exit 125");
    let data = |name: &str, text: String| UnitFile { name: name.to_string(), text, mode: DATA_MODE };
    // The delay, and 5 seconds for the script itself.
    let finish_ms = (u64::from(unit.restart.delay_s) + 5) * 1000;
    let mut out = vec![
        data("type", "longrun\n".to_string()),
        UnitFile { name: "run".to_string(), text: run, mode: MODE },
        UnitFile { name: "finish".to_string(), text: finish, mode: MODE },
        data("timeout-finish", format!("{finish_ms}\n")),
    ];
    if let Some(s) = unit.stop.timeout_s {
        out.push(data("timeout-kill", format!("{}\n", u64::from(s) * 1000)));
    }
    Ok(out)
}
