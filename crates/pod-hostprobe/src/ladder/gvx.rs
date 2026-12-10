//! The facts of `rungvx` for the rung [`super::Rung::Gvx`]: three outputs of
//! the binary become one [`Found`].
//!
//! The module runs nothing, as the rest of the ladder: the caller looks for
//! the binary (its store, then `PATH`), runs `rungvx --version`, `rungvx
//! info` and `rungvx run --help` with the standard output kept, and gives
//! the three texts to [`found`]. The rung needs no row of the findings:
//! `rungvx` is one process of the user, confined by Landlock and seccomp
//! (the line `Host Lockdown` of `info`), and it makes no user namespace.
//! Its line `Available Backends` says whether its systrap platform starts.
//!
//! The binary of the pin (the service `static-pkgs-gvx` of `pod-services`)
//! has the patches of PodUtils/static-pkgs. Only two show in the help of
//! `run`: `-link-socket` (the link mode of the network) and
//! `-allow-bind-attach` (the bind of a directory where the host has no
//! Landlock). A binary without them is another build, and the rung refuses
//! it.

use super::Found;

/// The three outputs of one `rungvx`, standard output only.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outputs<'a> {
    /// `rungvx --version`.
    pub version: &'a str,
    /// `rungvx info` (the text form, not `-f json`).
    pub info: &'a str,
    /// `rungvx run --help` (the flags of `run`).
    pub run_help: &'a str,
}

/// The flags of `run` that the patches of the pin add or that the rung
/// needs: the refusal names each one that the help lacks.
pub const FLAGS: [&str; 2] = ["-link-socket", "-allow-bind-attach"];

/// The version word of the first line of `--version`, for example
/// `v0.37.10002026120700+dirty`.
pub fn version_of(text: &str) -> Option<&str> {
    let mut words = text.lines().next()?.split_whitespace();
    (words.next()? == "rungvx").then(|| words.next()).flatten().filter(|v| v.starts_with('v'))
}

/// The value of the line `KEY:` in the text of `info`.
fn line_value<'a>(info: &'a str, key: &str) -> Option<&'a str> {
    info.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix(':')).map(str::trim)
}

/// True where the backend list of `info` names the systrap platform.
fn has_systrap(info: &str) -> bool {
    line_value(info, "Available Backends")
        .is_some_and(|v| v.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "systrap"))
}

/// True where the help of `run` lists `flag` at the start of a line.
fn lists_flag(help: &str, flag: &str) -> bool {
    help.lines().any(|l| l.trim_start().strip_prefix(flag).is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t'])))
}

/// What the caller found for `rungvx` at `path`: [`Found::Yes`] with the
/// version, the backend and the lockdown, or [`Found::No`] with the first
/// fact that refuses the rung.
pub fn found(path: &str, out: &Outputs) -> Found {
    let Some(version) = version_of(out.version) else {
        return Found::No(format!("rungvx at {path} prints no version: `rungvx --version` gave no line `rungvx vX`"));
    };
    if !has_systrap(out.info) {
        let backends = line_value(out.info, "Available Backends").filter(|v| !v.is_empty()).unwrap_or("no line");
        return Found::No(format!(
            "rungvx {version} at {path} has no systrap backend (Available Backends: {backends})"
        ));
    }
    let missing: Vec<&str> = FLAGS.into_iter().filter(|f| !lists_flag(out.run_help, f)).collect();
    if !missing.is_empty() {
        let list = missing.join(" and ");
        return Found::No(format!("rungvx {version} at {path} lacks {list} in `run`: it is not the build of the pin"));
    }
    let lockdown = line_value(out.info, "Host Lockdown").filter(|v| !v.is_empty()).unwrap_or("not named");
    Found::Yes(format!("rungvx {version} at {path}, backend systrap, host lockdown {lockdown}"))
}

#[cfg(test)]
mod tests;
