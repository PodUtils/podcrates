//! The headers of each upgrade of a held link, read again before each dial:
//! from files, or from the output of a command. A command can sign each
//! upgrade with a key that a local signer holds, so the held link keeps no
//! long-lived credential.
//!
//! A file is a secret file ([`pod_core::files::read_secret`]): the user's
//! own, with no access for other users, and one name. Its value is its
//! text, with no line break at its end. A command runs with no shell and
//! within a time limit; each line of its output is `Name: value`, and each
//! name must be one that the caller declared. No value goes into an error.

use std::path::PathBuf;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_ws::headers::{Header, Zeroizing};

/// The largest file of one header.
const MOST_FILE: u64 = 64 << 10;
/// How long a command may run by default.
pub const COMMAND_LIMIT: Duration = Duration::from_secs(10);

/// A command that writes headers.
#[derive(Debug, Clone)]
struct Command {
    program: String,
    args: Vec<String>,
    names: Vec<&'static str>,
    limit: Duration,
}

/// Where the headers of each upgrade come from. The names are fixed when
/// the caller makes it, and live as long as the process: the caller makes
/// one for each held link.
#[derive(Debug, Clone, Default)]
pub struct Upgrade {
    files: Vec<(&'static str, PathBuf)>,
    command: Option<Command>,
}

/// A name of the caller, kept for the life of the process: a header's name
/// in `pod-ws` is static, and an upgrade is made once for each link.
fn kept(name: impl Into<String>) -> &'static str {
    Box::leak(name.into().into_boxed_str())
}

fn config(text: String) -> Failure {
    Failure::new(Stage::WebSocket, Class::Config, text)
}

impl Upgrade {
    /// No header.
    pub fn none() -> Upgrade {
        Upgrade::default()
    }

    /// The header `name`, its value the text of the file `path`.
    pub fn file(mut self, name: impl Into<String>, path: impl Into<PathBuf>) -> Upgrade {
        self.files.push((kept(name), path.into()));
        self
    }

    /// The headers that `program` with `args` writes, each line
    /// `Name: value`; only the headers of `names`.
    pub fn command(mut self, program: impl Into<String>, args: Vec<String>, names: &[&str]) -> Upgrade {
        let names = names.iter().map(|n| kept(*n)).collect();
        self.command = Some(Command { program: program.into(), args, names, limit: COMMAND_LIMIT });
        self
    }

    /// The same, with the command's time limit `limit`.
    pub fn command_limit(mut self, limit: Duration) -> Upgrade {
        if let Some(command) = &mut self.command {
            command.limit = limit;
        }
        self
    }

    /// Whether no header comes from here.
    pub fn is_none(&self) -> bool {
        self.files.is_empty() && self.command.is_none()
    }

    /// The headers of the next upgrade: each file read again, the command
    /// run again. A file that cannot be read, a command that fails or
    /// writes a line it may not, is a failure of the class `Config`; a
    /// command past its limit, of the class `Timeout`.
    pub async fn headers(&self) -> Result<Vec<Header>, Failure> {
        let mut headers = Vec::new();
        for (name, path) in &self.files {
            headers.push((*name, read_file(name, path.clone()).await?));
        }
        if let Some(command) = &self.command {
            headers.extend(run(command.clone()).await?);
        }
        Ok(headers)
    }
}

/// The value of the header `name` in `path`.
async fn read_file(name: &str, path: PathBuf) -> Result<Zeroizing<String>, Failure> {
    let read = tokio::task::spawn_blocking(move || pod_core::files::read_secret(&path, MOST_FILE)).await;
    let bytes = Zeroizing::new(
        read.map_err(|e| config(format!("the file of the header {name}: {e}")))?
            .map_err(|e| config(format!("the file of the header {name}: {e}")))?,
    );
    let text =
        std::str::from_utf8(&bytes).map_err(|_| config(format!("the file of the header {name} is not UTF-8")))?;
    Ok(Zeroizing::new(text.trim_end_matches(['\r', '\n']).to_string()))
}

/// The headers that `command` writes.
async fn run(command: Command) -> Result<Vec<Header>, Failure> {
    let shown = pod_core::text::one_line(&command.program);
    let names = command.names.clone();
    let limit = command.limit;
    let ran = tokio::task::spawn_blocking(move || {
        let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
        pod_core::process::run_bounded(&command.program, &args, None, command.limit)
    })
    .await
    .map_err(|e| config(format!("the header command {shown}: {e}")))?;
    let ran = match ran {
        Ok(ran) => ran,
        Err(pod_core::process::RunFault::Limit(_)) => {
            let text = format!("the header command {shown} did not end within {} ms", limit.as_millis());
            return Err(Failure::new(Stage::WebSocket, Class::Timeout, text));
        }
        Err(e) => return Err(config(format!("the header command {shown}: {e}"))),
    };
    let mut ran = ran;
    let stdout = Zeroizing::new(std::mem::take(&mut ran.stdout));
    if !ran.success() {
        let code = ran.code.map_or("a signal".to_string(), |c| format!("code {c}"));
        // Its stderr alone: its stdout can hold a value.
        let said = ran.stderr.lines().map(str::trim).find(|l| !l.is_empty()).map(pod_core::text::one_line);
        let said = said.map(|s| format!(": {s}")).unwrap_or_default();
        return Err(config(format!("the header command {shown} ended with {code}{said}")));
    }
    parse(&stdout, &names).map_err(|why| config(format!("the header command {shown}: {why}")))
}

/// The headers of `output`, each line `Name: value`, each name one of
/// `names`. Blank lines are skipped. An error names a line by its number
/// and a header by its name, never a value.
pub fn parse(output: &str, names: &[&'static str]) -> Result<Vec<Header>, String> {
    let mut headers = Vec::new();
    for (i, line) in output.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(format!("line {} is not Name: value", i + 1));
        };
        let name = name.trim();
        let Some(known) = names.iter().find(|n| n.eq_ignore_ascii_case(name)) else {
            let name = pod_core::text::one_line(name);
            return Err(format!("line {} names the header {name:?}, which was not declared", i + 1));
        };
        headers.push((*known, Zeroizing::new(value.trim().to_string())));
    }
    Ok(headers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_a_declared_name_is_a_header_and_another_is_refused() {
        let names = ["Authorization", "X-Node-Signature"];
        let got = parse("authorization: Bearer abc\r\n\nX-Node-Signature:  s1 \n", &names).unwrap();
        let got: Vec<(&str, &str)> = got.iter().map(|(n, v)| (*n, v.as_str())).collect();
        assert_eq!(got, vec![("Authorization", "Bearer abc"), ("X-Node-Signature", "s1")]);
        let refused = parse("Cookie: secret-value\n", &names).unwrap_err();
        assert!(refused.contains("Cookie") && !refused.contains("secret-value"), "{refused}");
        let refused = parse("secret-value\n", &names).unwrap_err();
        assert!(!refused.contains("secret-value"), "{refused}");
    }
}
