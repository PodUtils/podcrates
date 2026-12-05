//! A marked block of `/etc/fstab` (`fstab(5)`) for a host with no systemd
//! (OpenRC mounts the lines of fstab with its service `localmount`, and
//! `netmount` the lines with `_netdev`). A program owns the lines between
//! `# BEGIN MARK` and `# END MARK`; each other line is the host's, and
//! stays as it is.
//!
//! A field of a line splits at blanks: a space, a tab and a backslash in a
//! field are `\040`, `\011` and `\134`, as `getmntent(3)` reads them.

use pod_core::{Class, Failure, Stage};

use crate::model::usage;
use crate::mount::{option_ok, text_ok};

/// One line of fstab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The device, `LABEL=`, `UUID=` or a remote place.
    pub spec: String,
    /// The mount point (an absolute path), or `none` for a swap.
    pub file: String,
    /// The type: `ext4`, `nfs`, `swap`.
    pub vfstype: String,
    /// The options; none: `defaults`.
    pub options: Vec<String>,
    /// The fifth field, for `dump`.
    pub freq: u8,
    /// The sixth field: the order of `fsck` (0: none, 1: the root, 2: other).
    pub passno: u8,
}

/// The first line of the block of `mark`.
pub fn begin(mark: &str) -> String {
    format!("# BEGIN {mark}")
}

/// The last line of the block of `mark`.
pub fn end(mark: &str) -> String {
    format!("# END {mark}")
}

/// The line of `entry`, each field escaped.
pub fn line(entry: &Entry) -> Result<String, Failure> {
    if entry.file != "none" && !entry.file.starts_with('/') {
        return Err(usage(format!("the mount point {:?}: give an absolute path, or none for a swap", entry.file)));
    }
    let mut fields = Vec::new();
    for (what, value) in [("the device", &entry.spec), ("the mount point", &entry.file), ("the type", &entry.vfstype)] {
        if value.is_empty() {
            return Err(usage(format!("{what}: give a value")));
        }
        text_ok(what, value)?;
        fields.push(escape(value));
    }
    for option in &entry.options {
        if option.is_empty() || option.contains(',') {
            return Err(usage(format!("the option {option:?}: give one option with no comma")));
        }
        option_ok(option)?;
    }
    let options = if entry.options.is_empty() { "defaults".to_string() } else { entry.options.join(",") };
    fields.extend([escape(&options), entry.freq.to_string(), entry.passno.to_string()]);
    Ok(fields.join(" "))
}

/// `table` with the block of `mark` replaced by the lines of `entries`
/// (where the block was, else at the end), or with no block when `entries`
/// is None; and whether a block was there. A table whose markers of
/// `mark` are not one whole block, or a mount point that a line of the host
/// or a second entry has, is refused (`Class::Config`), and nothing changes.
pub fn block(table: &str, mark: &str, entries: Option<&[Entry]>) -> Result<(String, bool), Failure> {
    if mark.is_empty() || mark.chars().any(char::is_control) {
        return Err(usage("the mark: give one line"));
    }
    let (first, last) = (begin(mark), end(mark));
    let lines: Vec<&str> = table.lines().collect();
    let starts: Vec<usize> = (0..lines.len()).filter(|&n| lines[n] == first).collect();
    let ends: Vec<usize> = (0..lines.len()).filter(|&n| lines[n] == last).collect();
    let at = match (starts.as_slice(), ends.as_slice()) {
        ([], []) => None,
        ([s], [e]) if s < e => Some((*s, *e)),
        _ => {
            return Err(config(format!(
                "the markers of {mark} in fstab are not one whole block: correct them by hand"
            )));
        }
    };
    let mut new = Vec::new();
    if let Some(entries) = entries {
        let host = lines.iter().enumerate().filter(|(n, _)| at.is_none_or(|(s, e)| *n < s || *n > e));
        let points: Vec<String> = host.filter_map(|(_, l)| mount_point(l)).collect();
        let mut taken: Vec<&str> = Vec::new();
        for entry in entries {
            let point = entry.file.as_str();
            if point != "none" && (points.iter().any(|p| p == point) || taken.contains(&point)) {
                return Err(config(format!(
                    "the mount point {point} has a line of fstab already: give one line alone"
                )));
            }
            taken.push(point);
            new.push(line(entry)?);
        }
        new.insert(0, first.clone());
        new.push(last.clone());
    }
    let mut out: Vec<String> = Vec::new();
    match at {
        Some((s, e)) => {
            out.extend(lines[..s].iter().map(|l| l.to_string()));
            out.extend(new);
            out.extend(lines[e + 1..].iter().map(|l| l.to_string()));
        }
        None => {
            out.extend(lines.iter().map(|l| l.to_string()));
            out.extend(new);
        }
    }
    let text: String = out.iter().map(|l| format!("{l}\n")).collect();
    Ok((text, at.is_some()))
}

/// The mount point of a line of fstab, decoded; None for a comment or a
/// blank line.
fn mount_point(line: &str) -> Option<String> {
    let line = line.trim_start();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let field = line.split_whitespace().nth(1)?;
    Some(field.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\"))
}

fn escape(field: &str) -> String {
    field.replace('\\', "\\134").replace(' ', "\\040").replace('\t', "\\011")
}

fn config(text: String) -> Failure {
    Failure::new(Stage::Host, Class::Config, text)
}
