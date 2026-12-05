//! A service script of OpenRC (`/etc/init.d/NAME`, mode 0755) that
//! `supervise-daemon` runs as a named account and starts again after each
//! end. The variables are those of `openrc-run(8)` and of
//! `supervise-daemon-guide.md` of OpenRC.
//!
//! `openrc-run` gives `command`, `command_args`, `command_user`,
//! `directory`, the logs and `supervise_daemon_args` to `eval`: a word
//! goes through the shell twice. Each word of the arguments and of the
//! variables is quoted for both, and a path of those keys must be plain
//! (no quote). The split of `eval` joins two blanks into one and expands a
//! pattern, so a word with two blanks in a row, a tab or one of `* ? [` is
//! refused.

use pod_core::Failure;

use crate::model::{Start, Unit, unsupported};
use crate::quote::sh_word;
use crate::svdir::{account, head, variables};

/// The directory of the service scripts.
pub const DIR: &str = "/etc/init.d";

/// The mode of a service script: `openrc-run` runs it.
pub const MODE: u32 = 0o755;

/// The name of the file of the script: `NAME`.
pub fn file_name(unit: &Unit) -> String {
    unit.name.clone()
}

/// The text of the script, after the checks of [`Unit::check`].
pub fn render(unit: &Unit) -> Result<String, Failure> {
    let user = account(unit, "OpenRC")?;
    if !unit.restart.always {
        return Err(unsupported(
            "supervise-daemon starts the program again after each end: give Restart::always, or a form with a rule \
             of exit codes",
        ));
    }
    let mut out = head("/sbin/openrc-run", unit);
    out.push(String::new());
    out.push(format!("description={}", quoted(&unit.description)));
    out.push("supervisor=supervise-daemon".to_string());
    out.push(format!("command={}", plain("the program", &unit.program.display().to_string())?));
    if !unit.args.is_empty() {
        let words: Vec<String> = unit
            .args
            .iter()
            .enumerate()
            .map(|(n, a)| twice(&format!("argument {}", n + 1), a))
            .collect::<Result<_, _>>()?;
        out.push(format!("command_args={}", quoted(&words.join(" "))));
    }
    out.push(format!("command_user={user}"));
    if let Some(dir) = &unit.dir {
        out.push(format!("directory={}", plain("the directory", &dir.display().to_string())?));
    }
    let mut env = Vec::new();
    for (note, key, value) in variables(unit) {
        out.extend(note.map(|n| format!("# {n}")));
        env.push(format!("--env {}", twice(&format!("the variable {key}"), &format!("{key}={value}"))?));
    }
    if !env.is_empty() {
        out.push(format!("supervise_daemon_args={}", quoted(&env.join(" "))));
    }
    if let Start::Notify { .. } = unit.start {
        out.push("# The program says READY=1 at $NOTIFY_SOCKET (sd_notify).".to_string());
        out.push("notify=socket:ready".to_string());
    }
    out.push(format!("respawn_delay={}", unit.restart.delay_s));
    out.push("# No limit of starts: a service that stays down locks out what only it reaches.".to_string());
    out.push("respawn_max=0".to_string());
    out.push(match unit.stop.timeout_s {
        Some(s) => format!("retry=SIGTERM/{s}/SIGKILL/5"),
        None => "retry=SIGTERM/forever".to_string(),
    });
    if unit.hardening.relaxed("UMask").is_none() {
        out.push("umask=077".to_string());
    }
    if unit.hardening.relaxed("NoNewPrivileges").is_none() {
        out.push("no_new_privs=yes".to_string());
    }
    if let Some(log) = &unit.log {
        let log = plain("the log", &log.display().to_string())?;
        out.extend([format!("output_log={log}"), format!("error_log={log}")]);
    }
    if unit.network {
        out.extend(["".to_string(), "depend() {".to_string(), "\tneed net".to_string(), "}".to_string()]);
    }
    if let Some(state) = &unit.state_dir {
        out.extend([
            String::new(),
            "# The state of the program, private to its account.".to_string(),
            "start_pre() {".to_string(),
            format!("\tcheckpath --directory --mode 0700 --owner {user} /var/lib/{state}"),
            "}".to_string(),
        ]);
    }
    Ok(out.join("\n") + "\n")
}

/// A value in single quotes, which the shell reads once.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// A path that `eval` reads as it is.
fn plain(what: &str, word: &str) -> Result<String, Failure> {
    if sh_word(word) == word {
        return Ok(word.to_string());
    }
    Err(unsupported(format!(
        "{what} {word}: openrc-run gives this key to eval; give letters, digits and /._-=:,@+ alone"
    )))
}

/// A word for the shell of `eval`, after the split of the expansion
/// before it.
fn twice(what: &str, word: &str) -> Result<String, Failure> {
    if word.contains("  ") || word.contains(['\t', '*', '?', '[']) {
        return Err(unsupported(format!(
            "{what}: openrc-run gives it to eval, which joins two blanks into one and expands * ? [ and a tab"
        )));
    }
    Ok(sh_word(word))
}
