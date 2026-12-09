//! The command line, the vulnerability files, zswap and audit.

use super::{NOT_READ, Row, auditnl, text};
use std::path::Path;

/// The words of `/proc/cmdline`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cmdline {
    /// Each word, in order. `None`: the file was not read.
    pub words: Option<Vec<String>>,
}

/// The options that change a rung or its speed.
const OPTIONS: &[&str] = &["pti", "fred", "nokaslr", "mitigations", "audit", "zswap.enabled", "zswap.compressor"];

impl Cmdline {
    pub(super) fn read(proc: &Path) -> Cmdline {
        Cmdline::parse(text(&proc.join("cmdline")).as_deref())
    }

    /// The words of a line; `None` is a file that was not read.
    pub fn parse(line: Option<&str>) -> Cmdline {
        Cmdline { words: line.map(|l| l.split_whitespace().map(String::from).collect()) }
    }

    /// The value of the last `key=value` word; `Some("")` for the word
    /// `key` with no value; `None` where the word is not there.
    pub fn value(&self, key: &str) -> Option<&str> {
        self.words.as_ref()?.iter().rev().find_map(|w| match w.split_once('=') {
            Some((k, v)) if k == key => Some(v),
            None if w == key => Some(""),
            _ => None,
        })
    }

    /// The last word `key` is `value`: `pti=off`.
    pub fn is(&self, key: &str, value: &str) -> bool {
        self.value(key) == Some(value)
    }

    pub(super) fn rows(&self) -> Vec<Row> {
        OPTIONS
            .iter()
            .map(|k| {
                let v = match (&self.words, self.value(k)) {
                    (None, _) => NOT_READ.to_string(),
                    (Some(_), None) => "not set".to_string(),
                    (Some(_), Some(v)) => v.to_string(),
                };
                Row::new(format!("cmdline.{k}"), v, "/proc/cmdline")
            })
            .collect()
    }
}

/// One file of `devices/system/cpu/vulnerabilities`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vuln {
    /// The file name, for example `meltdown`, `spec_rstack_overflow` or
    /// `tsa`.
    pub name: String,
    /// The line of the file, for example `Mitigation: PTI`.
    pub state: String,
}

impl Vuln {
    /// The kernel applies a mitigation (the line starts with `Mitigation`).
    pub fn mitigated(&self) -> bool {
        self.state.starts_with("Mitigation")
    }

    pub(super) fn read_all(sys: &Path) -> Vec<Vuln> {
        let Ok(rd) = std::fs::read_dir(sys.join("devices/system/cpu/vulnerabilities")) else {
            return Vec::new();
        };
        let mut v: Vec<Vuln> = rd
            .flatten()
            .filter_map(|e| Some(Vuln { name: e.file_name().to_str()?.to_string(), state: text(&e.path())? }))
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub(super) fn row(&self) -> Row {
        Row::new(
            format!("vuln.{}", self.name),
            self.state.clone(),
            format!("/sys/devices/system/cpu/vulnerabilities/{}", self.name),
        )
    }
}

/// The parameters of `/sys/module/zswap/parameters`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zswap {
    /// The directory exists: the kernel has zswap.
    pub present: bool,
    /// `enabled`: `Y`/`1` or `N`/`0`.
    pub enabled: Option<bool>,
    /// `compressor`, for example `zstd` or `lzo`.
    pub compressor: Option<String>,
    /// `zpool`, for example `zsmalloc` or `zbud`.
    pub zpool: Option<String>,
}

impl Zswap {
    pub(super) fn read(sys: &Path) -> Zswap {
        let dir = sys.join("module/zswap/parameters");
        let get = |n: &str| text(&dir.join(n));
        Zswap {
            present: dir.is_dir(),
            enabled: get("enabled").and_then(|v| match v.as_str() {
                "Y" | "y" | "1" => Some(true),
                "N" | "n" | "0" => Some(false),
                _ => None,
            }),
            compressor: get("compressor"),
            zpool: get("zpool"),
        }
    }

    pub(super) fn rows(&self) -> Vec<Row> {
        let src = "/sys/module/zswap/parameters";
        let word = |o: &Option<String>| o.clone().unwrap_or_else(|| NOT_READ.into());
        vec![
            Row::new(
                "zswap.enabled",
                match (self.present, self.enabled) {
                    (false, _) => "no zswap",
                    (true, Some(true)) => "yes",
                    (true, Some(false)) => "no",
                    (true, None) => NOT_READ,
                },
                format!("{src}/enabled"),
            ),
            Row::new("zswap.compressor", word(&self.compressor), format!("{src}/compressor")),
            Row::new("zswap.zpool", word(&self.zpool), format!("{src}/zpool")),
        ]
    }
}

/// The audit facts that need no privilege. The count of the rules comes
/// from the audit netlink (`AUDIT_LIST_RULES`), which needs
/// `CAP_AUDIT_CONTROL`: without it the count is `None` with a reason,
/// never a zero.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Audit {
    /// `/proc/self/loginuid` exists: the kernel has audit.
    pub compiled: bool,
    /// The value of `audit=` on the command line.
    pub cmdline: Option<String>,
    /// The count of the audit rules. `None` until [`Audit::read_rules`]
    /// runs, and where the kernel refuses.
    pub rules: Option<usize>,
    /// Why `rules` is `None`; `None` when it was not asked.
    pub rules_reason: Option<String>,
}

impl Audit {
    pub(super) fn read(proc: &Path, cmdline: &Cmdline) -> Audit {
        Audit {
            compiled: proc.join("self/loginuid").exists(),
            cmdline: cmdline.value("audit").map(String::from),
            rules: None,
            rules_reason: None,
        }
    }

    /// Ask the audit netlink of this host for the count of the rules.
    pub fn read_rules(&mut self) {
        match auditnl::rules() {
            Ok(n) => (self.rules, self.rules_reason) = (Some(n), None),
            Err(r) => (self.rules, self.rules_reason) = (None, Some(r.text())),
        }
    }

    pub(super) fn rows(&self) -> Vec<Row> {
        vec![
            Row::new("audit.compiled", if self.compiled { "yes" } else { "no" }, "/proc/self/loginuid"),
            Row::new("audit.cmdline", self.cmdline.clone().unwrap_or_else(|| "not set".into()), "/proc/cmdline"),
            match (self.rules, &self.rules_reason) {
                (Some(n), _) => Row::new("audit.rules", n.to_string(), "audit netlink"),
                (None, Some(why)) => Row::new("audit.rules", NOT_READ, format!("audit netlink: {why}")),
                (None, None) => Row::new("audit.rules", NOT_READ, "audit netlink (not asked)"),
            },
        ]
    }
}
