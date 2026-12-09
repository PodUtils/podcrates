//! The flags of `/proc/cpuinfo` and the x86-64 level that they give.

use super::{NOT_READ, Row, text};
use std::collections::BTreeSet;
use std::path::Path;

/// The micro-architecture levels of the x86-64 psABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    V1,
    V2,
    V3,
    V4,
}

impl Level {
    /// `x86-64-v1` to `x86-64-v4`.
    pub fn word(self) -> &'static str {
        match self {
            Level::V1 => "x86-64-v1",
            Level::V2 => "x86-64-v2",
            Level::V3 => "x86-64-v3",
            Level::V4 => "x86-64-v4",
        }
    }
}

/// The names of `/proc/cpuinfo` for the flags of each level above v1.
const V2: &[&str] = &["cx16", "lahf_lm", "popcnt", "sse4_1", "sse4_2", "ssse3"];
const V3: &[&str] = &["avx", "avx2", "bmi1", "bmi2", "f16c", "fma", "abm", "movbe", "xsave"];
const V4: &[&str] = &["avx512f", "avx512bw", "avx512cd", "avx512dq", "avx512vl"];

/// The flags that rows name one by one: they change a rung or its speed.
const NAMED: &[&str] = &["hypervisor", "avx2", "fsgsbase", "rdtscp", "cx16", "cpuid_fault", "fred"];

/// The CPU facts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cpu {
    /// The flags of the first CPU (`flags` on x86, `Features` on arm); empty
    /// where `/proc/cpuinfo` has none.
    pub flags: BTreeSet<String>,
    /// The x86-64 level; `None` on a host that is not x86-64 (no flag `lm`).
    pub level: Option<Level>,
    /// `/proc/cpuinfo` was read.
    pub read: bool,
}

impl Cpu {
    pub(super) fn read(proc: &Path) -> Cpu {
        match text(&proc.join("cpuinfo")) {
            Some(t) => Cpu::parse(&t),
            None => Cpu::default(),
        }
    }

    /// The facts of the text of `/proc/cpuinfo`.
    pub fn parse(cpuinfo: &str) -> Cpu {
        let line = cpuinfo.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            matches!(k.trim(), "flags" | "Features").then_some(v)
        });
        let flags: BTreeSet<String> = line.into_iter().flat_map(str::split_whitespace).map(String::from).collect();
        let all = |names: &[&str]| names.iter().all(|n| flags.contains(*n));
        let level = flags.contains("lm").then(|| {
            if !all(V2) {
                Level::V1
            } else if !all(V3) {
                Level::V2
            } else if !all(V4) {
                Level::V3
            } else {
                Level::V4
            }
        });
        Cpu { flags, level, read: cpuinfo.contains(':') }
    }

    /// The flag `name` is in the list.
    pub fn has(&self, name: &str) -> bool {
        self.flags.contains(name)
    }

    pub(super) fn rows(&self) -> Vec<Row> {
        let src = "/proc/cpuinfo";
        let mut rows = vec![Row::new(
            "cpu.level",
            self.level.map_or(if self.read { "not x86-64" } else { NOT_READ }, Level::word),
            src,
        )];
        for f in NAMED {
            let v = if !self.read {
                NOT_READ
            } else if self.has(f) {
                "yes"
            } else {
                "no"
            };
            rows.push(Row::new(format!("cpu.flag.{f}"), v, src));
        }
        rows
    }
}
