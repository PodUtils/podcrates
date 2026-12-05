//! A drop-in of systemd (`systemd.unit(5)`, "Description"):
//! `UNIT.d/NAME.conf` beside a unit, whose lines systemd reads after the
//! lines of the unit. An empty value resets a list first (`ExecStart=`).
//! The caller gives each value in the syntax of systemd; the drop-in
//! checks the names, the lines and the secrets alone.

use pod_core::Failure;

use crate::model::usage;
use crate::mount::text_ok;

/// The lines that one program adds to a unit of the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropIn {
    /// The unit that the drop-in changes: `NAME.service`, `NAME.mount`.
    pub unit: String,
    /// The name of the file with no `.conf`: `50-podinit`. systemd reads
    /// the drop-ins of a unit in the order of their names.
    pub name: String,
    /// The first comment: what wrote the drop-in.
    pub mark: String,
    /// Each line as its section, key and value, in order.
    pub lines: Vec<(String, String, String)>,
}

impl DropIn {
    pub fn new(unit: &str, name: &str, mark: &str) -> DropIn {
        DropIn { unit: unit.to_string(), name: name.to_string(), mark: mark.to_string(), lines: Vec::new() }
    }

    /// The line `KEY=VALUE` in the section `[SECTION]`.
    pub fn line(mut self, section: &str, key: &str, value: &str) -> DropIn {
        self.lines.push((section.to_string(), key.to_string(), value.to_string()));
        self
    }

    /// `UNIT.d/NAME.conf`, the path under a directory of units.
    pub fn path(&self) -> Result<String, Failure> {
        let unit_ok = |b: u8| b.is_ascii_alphanumeric() || b":_.@-\\".contains(&b);
        let kind = self.unit.rsplit_once('.');
        let unit_fine = kind.is_some_and(|(stem, kind)| {
            !stem.is_empty() && !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_lowercase())
        }) && self.unit.len() <= 255
            && self.unit.bytes().all(unit_ok);
        if !unit_fine {
            return Err(usage(format!("the unit {:?}: give NAME.KIND of A-Z a-z 0-9 :_.@-\\", self.unit)));
        }
        let name_fine = !self.name.is_empty()
            && self.name.len() <= 200
            && !self.name.starts_with('.')
            && self.name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-@".contains(&b));
        if !name_fine {
            return Err(usage(format!("the drop-in {:?}: give 1 to 200 of A-Z a-z 0-9 _.-@", self.name)));
        }
        Ok(format!("{}.d/{}.conf", self.unit, self.name))
    }

    /// The text of the drop-in: the sections in the order of their first
    /// line, each line in its order.
    pub fn render(&self) -> Result<String, Failure> {
        self.path()?;
        if self.mark.is_empty() {
            return Err(usage("the mark: give the name of what writes the drop-in"));
        }
        text_ok("the mark", &self.mark)?;
        if self.lines.is_empty() {
            return Err(usage("a drop-in with no line: give one line or more"));
        }
        let mut sections: Vec<&str> = Vec::new();
        for (section, key, value) in &self.lines {
            let section_fine = !section.is_empty() && section.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            let key_fine = !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric());
            if !section_fine || !key_fine {
                return Err(usage(format!("[{section}] {key}: give a section and a key of letters and digits")));
            }
            text_ok(&format!("the line {key}"), value)?;
            if !sections.contains(&section.as_str()) {
                sections.push(section);
            }
        }
        let mut out = vec![
            format!("# Written by {}.", self.mark),
            "# No secret is in this file, which each user may read.".to_string(),
        ];
        for (n, section) in sections.iter().enumerate() {
            if n > 0 {
                out.push(String::new());
            }
            out.push(format!("[{section}]"));
            for (_, key, value) in self.lines.iter().filter(|(s, _, _)| s == section) {
                out.push(format!("{key}={value}"));
            }
        }
        Ok(out.join("\n") + "\n")
    }
}
