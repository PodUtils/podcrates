//! The subordinate ids of a user (`/etc/subuid`, `/etc/subgid`) and the
//! tools that map them (`newuidmap`, `newgidmap`), PodUtils/podvm#754.
//!
//! Each line of the two files is `NAME:START:COUNT`, where `NAME` is a
//! user name or a decimal uid (gid). The reader keeps the first line of
//! the user, by name or by id. It refuses the whole file on a byte that
//! is not UTF-8, a line that does not parse, and a range past the last
//! id: a caller then maps one id, as with no file.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::sys::{self, Errno};

/// The subordinate uids.
pub const SUBUID: &str = "/etc/subuid";
/// The subordinate gids.
pub const SUBGID: &str = "/etc/subgid";
/// The tool that writes a `uid_map` of a range.
pub const NEWUIDMAP: &str = "newuidmap";
/// The tool that writes a `gid_map` of a range.
pub const NEWGIDMAP: &str = "newgidmap";
/// The directories of the tools where `PATH` is empty or not set.
pub const TOOL_DIRS: [&str; 4] = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];
/// The most bytes of a file that the reader reads.
const MOST: u64 = 1 << 20;

/// One range: the outer ids `start` to `start + count - 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: u32,
    pub count: u32,
}

/// The first range of the user `name` or of the id `id` in the bytes of a
/// file of subordinate ids. `Ok(None)`: no line of the user. `Err`: the
/// words of the first defect, and no range of the file is used. A line
/// that is empty or that starts with `#` is a comment. A line of count 0
/// gives no id, and the search goes on.
pub fn find(bytes: &[u8], name: Option<&str>, id: u32) -> Result<Option<Range>, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|e| format!("a byte that is not UTF-8 at byte {}", e.valid_up_to()))?;
    let id_word = id.to_string();
    let mut found = None;
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: &str| format!("line {}: {why}", at + 1);
        let fields: Vec<&str> = line.split(':').collect();
        let [who, start, count] = fields[..] else { return Err(bad("not NAME:START:COUNT")) };
        let number = |w: &str| w.parse::<u32>().ok().filter(|_| w.bytes().all(|b| b.is_ascii_digit()));
        let (Some(start), Some(count)) = (number(start), number(count)) else {
            return Err(bad("a start or a count that is not a decimal number of 32 bits"));
        };
        // The last id of the range is start + count - 1; u32::MAX is no id.
        if start.checked_add(count).is_none() {
            return Err(bad("the range goes past the last id"));
        }
        if who.is_empty() {
            return Err(bad("no name"));
        }
        let ours = who == id_word || name.is_some_and(|n| n == who);
        if found.is_none() && ours && count > 0 {
            found = Some(Range { start, count });
        }
    }
    Ok(found)
}

/// Why a file gives no range ([`look`]).
#[derive(Debug, PartialEq, Eq)]
pub enum Lack {
    /// The file is not there.
    Missing,
    /// The file is there and a read of it failed.
    Unreadable(String),
    /// The file has a defect ([`find`]): no range of it is used.
    Bad(String),
    /// The file has no usable line of the user.
    NoLine,
}

impl Lack {
    /// The short words of a row of the probe.
    pub fn word(&self) -> &'static str {
        match self {
            Lack::Missing => "missing",
            Lack::Unreadable(_) => "unreadable",
            Lack::Bad(_) => "bad line",
            Lack::NoLine => "no line",
        }
    }
}

/// The range of the user `name` or of `id` in the file `path`, or the
/// kind of the lack.
pub fn look(path: &str, name: Option<&str>, id: u32) -> Result<Range, Lack> {
    use std::io::Read;
    let mut bytes = Vec::new();
    let opened = std::fs::File::open(path).and_then(|f| f.take(MOST).read_to_end(&mut bytes));
    match opened {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Lack::Missing),
        Err(e) => return Err(Lack::Unreadable(e.to_string())),
        Ok(_) => {}
    }
    find(&bytes, name, id).map_err(Lack::Bad)?.ok_or(Lack::NoLine)
}

/// The range of the user `name` or of `id` in the file `path`, or the
/// words of why there is none: the file is missing or cannot be read, it
/// has a defect ([`find`]), or it has no line of the user.
pub fn read(path: &str, name: Option<&str>, id: u32) -> Result<Range, String> {
    look(path, name, id).map_err(|lack| match lack {
        Lack::Missing => format!("{path} is missing"),
        Lack::Unreadable(e) => format!("{path} cannot be read: {e}"),
        Lack::Bad(why) => format!("{path} is not used: {why}"),
        Lack::NoLine => format!("{path} has no line of {}", name.map_or(format!("{id}"), |n| format!("{n} or {id}"))),
    })
}

/// The value of one file in a row: `START:COUNT`, or the word of the lack.
pub fn word(path: &str, name: Option<&str>, id: u32) -> String {
    look(path, name, id).map_or_else(|l| l.word().to_string(), |r| format!("{}:{}", r.start, r.count))
}

/// What a tool of the maps is: `present+setuid` (mode `04000`, owner 0),
/// `present+caps` (the attribute `security.capability`), `present`.
pub fn tool_state(mode: u32, owner: u32, caps: bool) -> &'static str {
    match (mode & 0o4000 != 0 && owner == 0, caps) {
        (true, _) => "present+setuid",
        (false, true) => "present+caps",
        (false, false) => "present",
    }
}

/// The name of the first entry of `uid` in the text of a passwd file
/// (`name:password:uid:...`). A comment, a line of NIS (`+` or `-`) and a
/// line with fewer than three fields are passed over.
pub fn user_name(passwd: &str, uid: u32) -> Option<String> {
    passwd.lines().filter(|l| !l.starts_with(['#', '+', '-'])).find_map(|line| {
        let mut f = line.split(':');
        let (name, _, id) = (f.next()?, f.next()?, f.next()?);
        let usable = !name.is_empty() && !name.chars().any(|c| c.is_whitespace() || c.is_control());
        (usable && id.parse::<u32>().is_ok_and(|u| u == uid)).then(|| name.to_string())
    })
}

/// The path of the tool `name`: the first executable file of that name in
/// the directories of `path` (the value of `PATH`), or in [`TOOL_DIRS`]
/// where `path` is empty or not set. A directory of `PATH` that is not
/// absolute is passed over.
pub fn tool(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let dirs: Vec<PathBuf> = match path.filter(|p| !p.is_empty()) {
        Some(p) => std::env::split_paths(p).filter(|d| d.is_absolute()).collect(),
        None => TOOL_DIRS.iter().map(PathBuf::from).collect(),
    };
    let runs = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    dirs.into_iter().map(|d| d.join(name)).find(|p| runs(p))
}

/// In the parent: the maps of the child `pid` by `tools` (`newuidmap`,
/// `newgidmap`), the uid map first. Each word of a line is an argument of
/// the tool after the pid. `Err` gives the errno of a tool that did not
/// start, or `EPERM` for a tool that failed.
pub fn write(tools: &[PathBuf; 2], pid: i64, lines: (&[u8], &[u8])) -> Result<(), Errno> {
    for (tool, line) in tools.iter().zip([lines.0, lines.1]) {
        let words = String::from_utf8_lossy(line).split_whitespace().map(str::to_string).collect::<Vec<_>>();
        let status = Command::new(tool)
            .arg(pid.to_string())
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| Errno(e.raw_os_error().unwrap_or(sys::EIO.0)))?;
        if !status.success() {
            return Err(sys::EPERM);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
