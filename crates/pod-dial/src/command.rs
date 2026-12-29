//! One run of the command of the config: its words as they are, with no shell,
//! no input and a short list of variables, within a time and a size.

use std::process::Stdio;
use std::time::Duration;

use pod_core::{Class, Stage, text};
use tokio::io::{AsyncRead, AsyncReadExt as _};
use tokio::process::Child;
use tokio::time::timeout;
use zeroize::Zeroizing;

use crate::Error;
use crate::config::Command;
use crate::target::Variables;

/// The most bytes of the output.
const MOST: usize = 64 * 1024;
/// The time for the end of the output after the end of the program: a program
/// that it left behind can hold it open.
const REST: Duration = Duration::from_secs(1);
/// The bytes of the error output that are kept, the last ones.
const SAID: usize = 4 * 1024;

/// The variable that tells the command what the run is for ([`For`]).
const FOR: &str = "POD_DIAL_FOR";

/// The variables that each run gets, where the caller has them: the places of
/// the user and of the system, and no value that is a secret by its use.
const USUAL: [&str; 29] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "TZ",
    "TMPDIR",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
];

/// What a run is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum For {
    /// The headers of a dial.
    Dial,
    /// The headers of a second dial: the server refused the first ones.
    Refused,
    /// The proof for a connection that waits. The output is not read as headers.
    Proof,
}

impl For {
    fn word(self) -> &'static str {
        match self {
            For::Dial => "dial",
            For::Refused => "refused",
            For::Proof => "proof",
        }
    }

    /// Whether a run for `self` that is not at its end serves a caller that
    /// wants one for `other`. Each success is a proof. After a refusal, a run
    /// that does not know of it can give the same headers again.
    pub(crate) fn serves(self, other: For) -> bool {
        match other {
            For::Proof => true,
            For::Dial => self != For::Proof,
            For::Refused => self == For::Refused,
        }
    }
}

/// The exit code of a command that has to come again later.
const LATER: i32 = 75;
/// The exit code of a command whose user is signed out.
const SIGNED_OUT: i32 = 77;

fn failed(class: Class, words: String) -> Error {
    Error::new("credentials", Stage::Host, class, words)
}

/// The output of `command`. A drop of the future ends the program.
pub(crate) async fn run(command: &Command, why: For, variables: &Variables) -> Result<Zeroizing<Vec<u8>>, Error> {
    let name = command.program.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut start = tokio::process::Command::new(&command.program);
    start.args(&command.args).current_dir(&command.dir).env_clear();
    for variable in USUAL.into_iter().chain(command.variables.iter().map(String::as_str)) {
        if let Some(value) = variables(variable) {
            start.env(variable, value);
        }
    }
    start.env(FOR, why.word()).kill_on_drop(true);
    start.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    start.process_group(0);
    #[cfg(windows)]
    {
        /// The program gets a console with no window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        start.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = start
        .spawn()
        .map_err(|e| Error::config(format!("the command {name} did not start: {}", text::io_words(&e))))?;
    let mut group = Group::of(&child);
    // One byte past the bound tells an output that is too long.
    let mut out = Zeroizing::new(vec![0; MOST + 1]);
    let mut said = Vec::new();
    let ended = timeout(command.limit, ended(&mut child, &mut out, &mut said)).await;
    let (status, len) = match ended {
        Ok(Ok(ended)) => ended,
        Ok(Err(e)) => return Err(failed(Class::TempFail, format!("the command {name}: {}", text::io_words(&e)))),
        Err(_) => {
            let words = format!("the command {name} did not end within {} s", command.limit.as_secs());
            return Err(failed(Class::TempFail, words));
        }
    };
    // It ended by itself: what it started and left behind is its own.
    group.leave();
    if len > MOST {
        return Err(Error::config(format!("the command {name} wrote more than {} KiB", MOST / 1024)));
    }
    if status.success() {
        out.truncate(len);
        return Ok(out);
    }
    let said = String::from_utf8_lossy(&said);
    let said = said.lines().map(text::one_line).rfind(|line| !line.is_empty());
    let words = match &said {
        Some(line) => format!("the command {name}: {line}"),
        None => format!("the command {name} ended with {status}"),
    };
    let e = match status.code() {
        Some(SIGNED_OUT) => Error::new("signed_out", Stage::Host, Class::Refused, words),
        Some(LATER) => failed(Class::TempFail, words),
        _ => failed(Class::Refused, words),
    };
    Err(e.saying(said))
}

/// Until the program ended: its status and the length of its output in `out`.
/// What does not fit into `out` is read and dropped, so that the program does
/// not wait for its reader.
async fn ended(
    child: &mut Child,
    out: &mut [u8],
    said: &mut Vec<u8>,
) -> std::io::Result<(std::process::ExitStatus, usize)> {
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let mut len = 0;
    let status = {
        let mut read =
            std::pin::pin!(async { tokio::join!(first_bytes(stdout, out, &mut len), last_lines(stderr, said)) });
        tokio::select! {
            _ = &mut read => None,
            status = child.wait() => {
                let _ = timeout(REST, &mut read).await;
                Some(status?)
            }
        }
    };
    match status {
        Some(status) => Ok((status, len)),
        None => Ok((child.wait().await?, len)),
    }
}

/// Read `from` to its end, the first bytes into `out`: `len` counts them.
async fn first_bytes(from: Option<impl AsyncRead + Unpin>, out: &mut [u8], len: &mut usize) {
    let Some(mut from) = from else { return };
    let mut over = [0; 1024];
    loop {
        let room = if *len < out.len() { &mut out[*len..] } else { &mut over[..] };
        match from.read(room).await {
            Ok(0) | Err(_) => return,
            Ok(n) => *len = (*len + n).min(out.len()),
        }
    }
}
/// Read `from` to its end, and keep its last [`SAID`] bytes.
async fn last_lines(from: Option<impl AsyncRead + Unpin>, said: &mut Vec<u8>) {
    let Some(mut from) = from else { return };
    let mut part = [0; 1024];
    while let Ok(n @ 1..) = from.read(&mut part).await {
        said.extend_from_slice(&part[..n]);
        let over = said.len().saturating_sub(SAID);
        said.drain(..over);
    }
}

/// The process group of a run, which ends when the run is given up. Windows has
/// no such group: the program alone ends there.
struct Group(Option<u32>);

impl Group {
    fn of(child: &Child) -> Group {
        Group(child.id())
    }

    fn leave(&mut self) {
        self.0 = None;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(group) = self.0.and_then(|id| libc::pid_t::try_from(id).ok()) {
            // SAFETY: a signal to the process group that the start made. A group
            // with no member gives ESRCH.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
}

#[cfg(all(test, unix))]
#[path = "command_tests.rs"]
mod tests;

#[cfg(all(test, windows))]
#[path = "command_windows_tests.rs"]
mod tests;
