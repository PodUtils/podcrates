//! A mount unit (`systemd.mount(5)`) and a swap unit (`systemd.swap(5)`) of
//! systemd, and the name of a unit of a path (`systemd-escape --path`,
//! "String Escaping for Inclusion in Unit Names" of `systemd.unit(5)`).
//! systemd takes a mount unit only when its name is the escaped `Where=`,
//! and a swap unit of a file or a device by the escaped `What=`.

use std::path::{Path, PathBuf};

use pod_core::Failure;

use crate::model::usage;
use crate::secret::{looks_secret, names_secret};

/// A file system that systemd mounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    /// `What=`: a device, a label (`LABEL=root`), or a remote place.
    pub what: String,
    /// `Where=`: the absolute path of the mount point, which the unit holds
    /// as [`normal`] gives it.
    pub place: PathBuf,
    /// `Type=`; None: the kernel finds the type.
    pub fs_type: Option<String>,
    /// `Options=`, joined with commas.
    pub options: Vec<String>,
    pub description: String,
    /// The first comment: what wrote the unit.
    pub mark: String,
    /// True: a file system of the network, which waits for the network and
    /// is wanted by `remote-fs.target`.
    pub network: bool,
}

/// A swap file or a swap device that systemd turns on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swap {
    /// `What=`: the absolute path of the file or of the device, which the
    /// unit holds as [`normal`] gives it.
    pub what: PathBuf,
    /// `Priority=`; None: the default of the kernel.
    pub priority: Option<i32>,
    /// `Options=`, joined with commas.
    pub options: Vec<String>,
    pub description: String,
    pub mark: String,
}

impl Mount {
    /// A mount of `what` at `place`, local, with no type and no option.
    pub fn new(what: &str, place: &Path, mark: &str) -> Mount {
        Mount {
            what: what.to_string(),
            place: place.to_path_buf(),
            fs_type: None,
            options: Vec::new(),
            description: format!("{what} at {}", place.display()),
            mark: mark.to_string(),
            network: false,
        }
    }

    /// `ESCAPED.mount`, the name that systemd takes for this `Where=`.
    pub fn file_name(&self) -> Result<String, Failure> {
        Ok(format!("{}.mount", path_name(&self.place)?))
    }

    /// The text of the unit.
    pub fn render(&self) -> Result<String, Failure> {
        self.file_name()?;
        let place = normal(&self.place)?;
        if place.contains('%') {
            return Err(usage(format!("the mount point {place}: a % is not taken, as systemd reads Where= as it is")));
        }
        text_ok("the source of the mount", &self.what)?;
        let mut out = head(&self.mark, &self.description)?;
        if self.network {
            out.extend(["Wants=network-online.target", "After=network-online.target"].map(String::from));
        }
        out.extend([String::new(), "[Mount]".to_string(), format!("What={}", self.what.replace('%', "%%"))]);
        out.push(format!("Where={place}"));
        if let Some(kind) = &self.fs_type {
            let fine = !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b));
            if !fine {
                return Err(usage(format!("the type {kind:?}: give letters, digits and ._+- alone")));
            }
            out.push(format!("Type={kind}"));
        }
        out.extend(options(&self.options)?);
        let target = if self.network { "remote-fs.target" } else { "local-fs.target" };
        out.extend([String::new(), "[Install]".to_string(), format!("WantedBy={target}")]);
        Ok(out.join("\n") + "\n")
    }
}

impl Swap {
    /// A swap of the file or the device `what`, with no priority and no
    /// option.
    pub fn new(what: &Path, mark: &str) -> Swap {
        Swap {
            what: what.to_path_buf(),
            priority: None,
            options: Vec::new(),
            description: format!("swap at {}", what.display()),
            mark: mark.to_string(),
        }
    }

    /// `ESCAPED.swap`, the name that systemd takes for this `What=`.
    pub fn file_name(&self) -> Result<String, Failure> {
        Ok(format!("{}.swap", path_name(&self.what)?))
    }

    /// The text of the unit.
    pub fn render(&self) -> Result<String, Failure> {
        self.file_name()?;
        let mut out = head(&self.mark, &self.description)?;
        out.extend([String::new(), "[Swap]".to_string()]);
        out.push(format!("What={}", normal(&self.what)?.replace('%', "%%")));
        out.extend(self.priority.map(|p| format!("Priority={p}")));
        out.extend(options(&self.options)?);
        out.extend([String::new(), "[Install]".to_string(), "WantedBy=swap.target".to_string()]);
        Ok(out.join("\n") + "\n")
    }
}

/// The name of the unit of `path`, as `systemd-escape --path` gives it:
/// the [`normal`] path with no first `/`, each `/` a `-`, and each byte that
/// is not of `A-Z a-z 0-9 : _ .` (and a first `.`) as `\xNN`. `/` is `-`.
pub fn path_name(path: &Path) -> Result<String, Failure> {
    let text = normal(path)?;
    if text == "/" {
        return Ok("-".to_string());
    }
    let mut out = String::new();
    for (n, b) in text[1..].bytes().enumerate() {
        match b {
            b'/' => out.push('-'),
            b'.' if n == 0 => out.push_str("\\x2e"),
            b if b.is_ascii_alphanumeric() || b":_.".contains(&b) => out.push(char::from(b)),
            b => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    Ok(out)
}

/// `path` as systemd simplifies it before a name: no `//`, no last `/` and
/// no `.`. A path that is not absolute, or that holds `..` or a control
/// character, is refused.
pub fn normal(path: &Path) -> Result<String, Failure> {
    let text = path.to_str().ok_or_else(|| usage(format!("{}: give a path of UTF-8", path.display())))?;
    if !text.starts_with('/') || text.split('/').any(|c| c == "..") || text.chars().any(char::is_control) {
        return Err(usage(format!("{text}: give an absolute path with no .. and no control character")));
    }
    let parts: Vec<&str> = text.split('/').filter(|c| !c.is_empty() && *c != ".").collect();
    Ok(format!("/{}", parts.join("/")))
}

/// The mark, the comment and the start of `[Unit]`, shared by each unit of
/// this module and by [`crate::nftables`].
pub(crate) fn head(mark: &str, description: &str) -> Result<Vec<String>, Failure> {
    if mark.is_empty() {
        return Err(usage("the mark: give the name of what writes the unit"));
    }
    text_ok("the mark", mark)?;
    text_ok("the description", description)?;
    Ok(vec![
        format!("# Written by {mark}."),
        "# No secret is in this file, which each user may read.".to_string(),
        "[Unit]".to_string(),
        format!("Description={}", description.replace('%', "%%")),
    ])
}

/// A value of one line, with no secret in it.
pub(crate) fn text_ok(what: &str, value: &str) -> Result<(), Failure> {
    if value.chars().any(char::is_control) {
        return Err(usage(format!("{what}: a line break or a control character, which no unit can hold")));
    }
    if let Some(rule) = looks_secret(value) {
        return Err(usage(format!("{what} looks like a secret ({rule}): give the path of a private file")));
    }
    Ok(())
}

/// `Options=` with `%` doubled, as systemd expands a specifier there, after
/// [`option_ok`] of each.
fn options(list: &[String]) -> Result<Option<String>, Failure> {
    for option in list {
        option_ok(option)?;
    }
    Ok((!list.is_empty()).then(|| format!("Options={}", list.join(",").replace('%', "%%"))))
}

/// A mount option with no secret: an option whose key names a secret and
/// whose value is not an absolute path (`password=WORD`) is refused; give a
/// file of credentials (`credentials=PATH`).
pub(crate) fn option_ok(option: &str) -> Result<(), Failure> {
    let (key, value) = option.split_once('=').unwrap_or((option, "/"));
    if names_secret(key) && !value.starts_with('/') {
        return Err(usage(format!("the option {key}: it names a secret; give a file of credentials")));
    }
    text_ok(&format!("the option {key}"), option)
}
