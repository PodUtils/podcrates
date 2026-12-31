//! The config: one JSON object in a private file. It names each secret, and
//! has none.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pod_core::http1::is_tchar;
use pod_ws::url::WsUrl;
use serde::Deserialize;

use crate::Error;
use crate::account::Account;
use crate::runs::Runs;

/// The most bytes of a config.
const MOST: u64 = 64 * 1024;
/// The most secret headers.
const HEADERS: usize = 16;
/// The longest name of a header.
const NAME: usize = 64;
/// The seconds of a run of the command, and the most that a config can give.
const LIMIT: u64 = 20;
const LIMIT_MOST: u64 = 300;
/// The most seconds between two proofs.
const PROOF_MOST: u64 = 86_400;

/// How a server is reached.
///
/// ```json
/// {
///   "url": "wss://portal.example/ws",
///   "origin": "https://portal.example",
///   "ca_file": "ca.pem",
///   "headers": {"X-Token": {"file": "token"}},
///   "command": {
///     "run": ["/usr/bin/python3", "credentials.py"],
///     "headers": ["Cookie"],
///     "variables": ["HTTPS_PROXY"],
///     "limit_seconds": 20,
///     "proof_seconds": 300
///   }
/// }
/// ```
///
/// The targets of one config, and of its clones, share the runs of its command:
/// one runs at a time, and each caller that waits gets its result.
#[derive(Debug, Clone)]
pub struct Config {
    pub(crate) url: WsUrl,
    pub(crate) origin: Option<String>,
    pub(crate) ca_file: Option<PathBuf>,
    /// Each secret header of a file.
    pub(crate) files: Vec<(&'static str, PathBuf)>,
    pub(crate) runs: Option<Arc<Runs>>,
    pub(crate) account: Arc<Account>,
}

/// The command that gives secret headers.
#[derive(Clone)]
pub(crate) struct Command {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<String>,
    /// The directory of the config.
    pub(crate) dir: PathBuf,
    /// The headers that it gives, each time.
    pub(crate) headers: Vec<&'static str>,
    /// The variables that it gets beside the usual ones.
    pub(crate) variables: Vec<String>,
    /// The time of one run.
    pub(crate) limit: Duration,
    /// Its success proves the right to a connection that waits, and it runs
    /// again after this time.
    pub(crate) proof: Option<Duration>,
}

/// With no word of the command: a user can put a secret there.
impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = f.debug_struct("Command");
        shown.field("program", &self.program).field("args", &self.args.len()).field("headers", &self.headers);
        shown.field("limit", &self.limit).field("proof", &self.proof).finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    url: String,
    origin: Option<String>,
    ca_file: Option<PathBuf>,
    #[serde(default)]
    headers: BTreeMap<String, Source>,
    command: Option<RawCommand>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    File(PathBuf),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCommand {
    run: Vec<String>,
    headers: Vec<String>,
    #[serde(default)]
    variables: Vec<String>,
    limit_seconds: Option<u64>,
    proof_seconds: Option<u64>,
}

impl Config {
    /// The config of the file `path`, which must be private: another user who
    /// can change it chooses the command. A path in it that is not absolute
    /// starts at the directory of the file.
    pub fn read(path: &Path) -> Result<Config, Error> {
        let path = std::path::absolute(path).map_err(|e| Error::config(format!("{}: {e}", path.display())))?;
        let bytes = pod_core::files::read_secret(&path, MOST).map_err(Error::config)?;
        let dir = path.parent().unwrap_or(&path);
        Config::parse(&bytes, dir).map_err(|e| Error::config(format!("{}: {e}", path.display())))
    }

    /// The config in `json`, whose paths start at the absolute directory `dir`.
    pub fn parse(json: &[u8], dir: &Path) -> Result<Config, Error> {
        // The words of serde quote a value, and a value can be a secret that
        // was put in the wrong place: the line and the column say where it is.
        let raw: Raw = serde_json::from_slice(json).map_err(|e| {
            Error::config(format!("not a config of a portal at line {} column {}", e.line(), e.column()))
        })?;
        let url = WsUrl::parse(&raw.url).map_err(Error::config)?;
        if url.target.contains('?') {
            return Err(Error::config("the url has a query, and the server logs it: give a secret in a header"));
        }
        if !url.tls && !pod_proxy::env::is_loopback(&url.host) {
            return Err(Error::config("the url is ws://, which sends the secrets in cleartext: give wss://"));
        }
        if raw.origin.as_ref().is_some_and(|origin| origin.contains(|c: char| c.is_control() || c.is_whitespace())) {
            return Err(Error::config("the origin has a space or a control character"));
        }
        let given = raw.command.iter().flat_map(|command| &command.headers);
        let names = names(raw.headers.keys().chain(given))?;
        let (of_files, of_command) = names.split_at(raw.headers.len());
        let files = of_files.iter().copied().zip(raw.headers.into_values());
        let files = files.map(|(name, Source::File(path))| (name, dir.join(path))).collect();
        let command = raw.command.map(|command| command.checked(of_command.to_vec(), dir)).transpose()?;
        let account = Arc::<Account>::default();
        let runs = command.map(|command| Runs::new(command, account.clone()));
        let ca_file = raw.ca_file.map(|path| dir.join(path));
        Ok(Config { url, origin: raw.origin, ca_file, files, runs, account })
    }

    /// The URL of the server, for a line.
    pub fn shown(&self) -> String {
        self.url.shown()
    }

    /// Something changed for the user, as a new sign-in or a sign-out. After the
    /// command said `signed_out`, it does not run before this call: each dial
    /// gives that error again. Each connection that waits ahead is closed, as it
    /// can be one of another sign-in, and a target that was refused is dialed
    /// again at once.
    pub fn changed(&self) {
        self.account.changed();
    }
}

/// The names of the secret headers, checked. A road takes a name for the life
/// of the program, so each config leaves its names there: [`HEADERS`] times
/// [`NAME`] bytes at most.
fn names<'a>(given: impl Iterator<Item = &'a String>) -> Result<Vec<&'static str>, Error> {
    let mut names: Vec<&'static str> = Vec::new();
    for name in given {
        if name.is_empty() || name.len() > NAME || !name.bytes().all(is_tchar) {
            return Err(Error::config("a name of the headers is not the name of an HTTP header"));
        }
        if name.eq_ignore_ascii_case("origin") {
            return Err(Error::config("the Origin has its own key: origin"));
        }
        if names.iter().any(|other| other.eq_ignore_ascii_case(name)) {
            return Err(Error::config(format!("the header {name} has two sources")));
        }
        if names.len() == HEADERS {
            return Err(Error::config(format!("more than {HEADERS} headers")));
        }
        names.push(Box::leak(name.clone().into_boxed_str()));
    }
    Ok(names)
}

impl RawCommand {
    fn checked(self, headers: Vec<&'static str>, dir: &Path) -> Result<Command, Error> {
        let mut words = self.run.into_iter();
        let program = PathBuf::from(words.next().unwrap_or_default());
        // A search would take the program from a directory that another one
        // names, and Windows runs a batch file in a shell.
        if !program.is_absolute() {
            return Err(Error::config("the first word of command.run is not the absolute path of a program"));
        }
        let batch = |end: &std::ffi::OsStr| end.eq_ignore_ascii_case("bat") || end.eq_ignore_ascii_case("cmd");
        if program.extension().is_some_and(batch) {
            return Err(Error::config("command.run names a batch file, which needs a shell: name a program"));
        }
        if headers.is_empty() && self.proof_seconds.is_none() {
            return Err(Error::config("the command gives no header and no proof"));
        }
        let limit = self.limit_seconds.unwrap_or(LIMIT);
        if !(1..=LIMIT_MOST).contains(&limit) {
            return Err(Error::config(format!("limit_seconds is not from 1 to {LIMIT_MOST}")));
        }
        if self.proof_seconds.is_some_and(|proof| !(1..=PROOF_MOST).contains(&proof)) {
            return Err(Error::config(format!("proof_seconds is not from 1 to {PROOF_MOST}")));
        }
        let proof = self.proof_seconds.map(Duration::from_secs);
        let (args, dir, limit) = (words.collect(), dir.to_path_buf(), Duration::from_secs(limit));
        Ok(Command { program, args, dir, headers, variables: self.variables, limit, proof })
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
