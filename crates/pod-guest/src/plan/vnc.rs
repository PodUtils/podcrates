//! `-vnc` only where the emulator takes it. A build of QEMU with no VNC
//! (the static QEMU of static-pkgs) ends at once with "invalid option" on
//! a line with `-vnc`. The option list of `-help` names the options of the
//! build.

use std::path::Path;
use std::process::{Command, Stdio};

use pod_core::Class;

use super::Plan;
use crate::{Result, failure};

/// Whether the text of `-help` lists `-vnc`: a line that starts with
/// `-vnc `.
pub fn help_has_vnc(help: &str) -> bool {
    help.lines().any(|l| l.starts_with("-vnc "))
}

/// Whether `emulator -help` lists `-vnc`. An emulator that does not start
/// lists nothing.
pub fn has_vnc(emulator: &Path) -> bool {
    Command::new(emulator)
        .arg("-help")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| help_has_vnc(&String::from_utf8_lossy(&o.stdout)))
}

/// The line of the cause when the emulator has no VNC.
fn no_vnc(emulator: &Path) -> String {
    format!("{} lists no -vnc in its -help (a build with no VNC)", emulator.display())
}

impl Plan {
    /// Remove the VNC socket of the options when the emulator does not
    /// list `-vnc`, and give the line of the cause for the caller to show.
    /// `None`: the plan stays as it is.
    pub fn fit_vnc(&mut self) -> Option<String> {
        self.options.vnc.as_ref()?;
        let listed = has_vnc(&self.emulator);
        self.fit_vnc_to(listed)
    }

    /// [`Plan::fit_vnc`] with the answer of [`has_vnc`] from the caller.
    pub fn fit_vnc_to(&mut self, listed: bool) -> Option<String> {
        if listed || self.options.vnc.is_none() {
            return None;
        }
        self.options.vnc = None;
        Some(format!("{}: the guest runs with no VNC", no_vnc(&self.emulator)))
    }
}

/// The check before a spawn: a plan with a VNC socket and an emulator that
/// does not list `-vnc` is refused with the cause, in place of an emulator
/// that ends at once. A caller that wants the run with no VNC calls
/// [`Plan::fit_vnc`] first.
pub(crate) fn check(plan: &Plan) -> Result<()> {
    if plan.options.vnc.is_none() || has_vnc(&plan.emulator) {
        return Ok(());
    }
    Err(failure(Class::Unavailable, format!("{}; Plan::fit_vnc removes the VNC socket", no_vnc(&plan.emulator))))
}
