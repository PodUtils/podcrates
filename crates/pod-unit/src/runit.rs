//! A service directory of runit (`/etc/sv/NAME`): `run` and `finish`, each
//! of mode 0755, as `runsv(8)` reads them. `run` changes to the account
//! with `chpst -u` and runs the program; `runsv` starts it again after each
//! end, after `finish`.
//!
//! `finish` takes the exit code of `run` as `$1` (`runsv(8)`; -1 after a
//! signal). After 64 or 78, and after 0 when the unit restarts after a
//! failure alone, it says `sv down .` (`sv(8)`: a name with a dot is a
//! directory from the current one, which is the service directory), so
//! `runsv` starts no loop; else it waits for the delay.
//!
//! runit has no file of variables, no state directory, no limit of the
//! time of a stop and no order after the network: a unit with a file of
//! variables or a state directory is refused; the time of a stop is the
//! `-w` of the caller's `sv`.

use pod_core::Failure;

use crate::model::{Unit, UnitFile};
use crate::svdir::{account, finish_script, run_script};

/// The directory of the service directories of most hosts with runit; the
/// directory that `runsvdir` reads links to each one.
pub const DIR: &str = "/etc/sv";

/// The mode of `run` and `finish`.
pub const MODE: u32 = 0o755;

/// The files of the service directory `NAME`, after the checks of
/// [`Unit::check`].
pub fn files(unit: &Unit) -> Result<Vec<UnitFile>, Failure> {
    let user = account(unit, "runit")?;
    let run = run_script(unit, "runit", &["chpst", "-u", user])?;
    let finish = finish_script(unit, "runsv gives the exit code of run as $1, -1 after a signal.", "exec sv down .");
    Ok(vec![
        UnitFile { name: "run".to_string(), text: run, mode: MODE },
        UnitFile { name: "finish".to_string(), text: finish, mode: MODE },
    ])
}
