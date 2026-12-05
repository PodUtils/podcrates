//! The parts that OpenRC, runit and s6 share: each runs the program from a
//! script of the shell as a named account of the system, and none reads a
//! file of variables of systemd.

use pod_core::Failure;

use crate::model::{Scope, Unit, unsupported, usage};
use crate::quote::sh_word;
use crate::systemd::user_ok;

/// The account of `unit` for the manager `form`, after the checks of
/// [`Unit::check`] and the checks that these forms share.
pub(crate) fn account<'a>(unit: &'a Unit, form: &str) -> Result<&'a str, Failure> {
    unit.check()?;
    let user = match &unit.scope {
        Scope::User => {
            return Err(usage(format!("{form} holds a service of the system here: give Unit::system(Some(ACCOUNT))")));
        }
        Scope::System { run_as: None } => {
            return Err(unsupported(format!("{form} makes no account for a service: name the account")));
        }
        Scope::System { run_as: Some(user) } => user,
    };
    if !user_ok(user) {
        return Err(usage(format!("the account {user:?}: give 1 to 32 of A-Z a-z 0-9 _ . -, not first a -")));
    }
    if unit.env_file.is_some() {
        return Err(unsupported(format!("{form} reads no file of variables: give the file to the program")));
    }
    Ok(user)
}

/// The variables of the program and the paths of its secrets, in order,
/// each with the comment that goes above it.
pub(crate) fn variables(unit: &Unit) -> Vec<(Option<String>, String, String)> {
    let mut out: Vec<(Option<String>, String, String)> = unit
        .env
        .iter()
        .map(|e| {
            let note =
                e.placeholder.then(|| format!("{}: a placeholder, which the broker swaps for its secret.", e.key));
            (note, e.key.clone(), e.value.clone())
        })
        .collect();
    out.extend(unit.secrets.iter().map(|s| {
        let note = format!("The secret {}: the path of its private file.", s.name);
        (Some(note), s.variable.clone(), s.path.display().to_string())
    }));
    out
}

/// The first lines of each script: the interpreter and the mark.
pub(crate) fn head(interpreter: &str, unit: &Unit) -> Vec<String> {
    vec![
        format!("#!{interpreter}"),
        format!("# Written by {}.", unit.mark),
        "# No secret is in this file, which each user may read.".to_string(),
    ]
}

/// The script `run` of runit and s6. `setuid` is the program of the
/// manager that changes to the account, with its words.
pub(crate) fn run_script(unit: &Unit, form: &str, setuid: &[&str]) -> Result<String, Failure> {
    if unit.state_dir.is_some() {
        return Err(unsupported(format!("{form} makes no state directory: give the directory to the program")));
    }
    let mut out = head("/bin/sh", unit);
    match &unit.log {
        Some(log) => out.push(format!("exec >>{} 2>&1", sh_word(&log.display().to_string()))),
        None => {
            out.push("# stderr goes to the log service with stdout, when the directory has one.".to_string());
            out.push("exec 2>&1".to_string());
        }
    }
    if unit.hardening.relaxed("UMask").is_none() {
        out.push("umask 077".to_string());
    }
    if let Some(dir) = &unit.dir {
        // A directory that went away is no reason to stay down.
        out.push(format!("cd {} 2>/dev/null || :", sh_word(&dir.display().to_string())));
    }
    for (note, key, value) in variables(unit) {
        out.extend(note.map(|n| format!("# {n}")));
        out.push(format!("export {}", sh_word(&format!("{key}={value}"))));
    }
    let words = setuid
        .iter()
        .map(|w| w.to_string())
        .chain(std::iter::once(unit.program.display().to_string()))
        .chain(unit.args.iter().cloned());
    out.push(format!("exec {}", words.map(|w| sh_word(&w)).collect::<Vec<_>>().join(" ")));
    Ok(out.join("\n") + "\n")
}

/// The script `finish`, which the supervisor runs after each end of `run`
/// with the exit code in `$1`. `stop` keeps the service down: after an exit
/// code of [`crate::Restart::prevent`], and after 0 when the unit restarts
/// after a failure alone. Else the script waits for the delay of a start
/// again.
pub(crate) fn finish_script(unit: &Unit, code_note: &str, stop: &str) -> String {
    let mut out = head("/bin/sh", unit);
    let mut codes: Vec<String> = Vec::new();
    if !unit.restart.always {
        codes.push("0".to_string());
    }
    codes.extend(unit.restart.prevent.iter().map(u8::to_string));
    if !codes.is_empty() {
        out.push(format!("# {code_note}"));
        if !unit.restart.prevent.is_empty() {
            out.push("# 64 and 78: a usage or a configuration, or a revoked credential: no start helps.".to_string());
        }
        out.extend(["case \"$1\" in".to_string(), format!("{}) {stop} ;;", codes.join("|")), "esac".to_string()]);
    }
    out.push("# The wait before a start again.".to_string());
    out.push(format!("exec sleep {}", unit.restart.delay_s));
    out.join("\n") + "\n"
}
