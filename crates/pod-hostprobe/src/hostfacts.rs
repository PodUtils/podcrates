//! The facts of a host that change a rung or its speed.
//!
//! Each fact is a [`Row`] with its value and its source file. The reader
//! takes the roots of `/proc` and `/sys` ([`Roots`]), needs no privilege and
//! changes nothing: a file that is missing or not readable is a fact that is
//! absent (`None`, an empty list), never a guess. The tests read made-up
//! trees, so no test depends on its host.
//!
//! The rows are the CPU flags and the x86-64 level (`cpu`), the
//! `rotational` flag of each disk (`disk`), the kernel command line, the
//! words of the vulnerability files, the parameters of zswap and the audit
//! facts (`kernel`), and the PVM readiness that follows from them
//! (`ready`).

mod auditnl;
mod cpu;
mod disk;
mod kernel;
mod ready;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

pub use cpu::{Cpu, Level};
pub use disk::Disk;
pub use kernel::{Audit, Cmdline, Vuln, Zswap};
pub use ready::{PVM_FLAGS, Readiness};

/// The roots that the reader takes its files from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    /// `/proc` on a host.
    pub proc: PathBuf,
    /// `/sys` on a host.
    pub sys: PathBuf,
}

impl Roots {
    /// The roots of this host.
    pub fn host() -> Roots {
        Roots { proc: "/proc".into(), sys: "/sys".into() }
    }
}

/// One fact: a name, its value and the file that it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// For example `cpu.level` or `zswap.compressor`.
    pub name: String,
    /// The value as text; `not read` where the source gives none.
    pub value: String,
    /// The file or directory of the value, under `/proc` or `/sys`.
    pub source: String,
}

impl Row {
    fn new(name: impl Into<String>, value: impl Into<String>, source: impl Into<String>) -> Row {
        Row { name: name.into(), value: value.into(), source: source.into() }
    }
}

/// The value of a row whose source gives none.
pub const NOT_READ: &str = "not read";

/// The facts of one host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFacts {
    /// The CPU flags and the x86-64 level.
    pub cpu: Cpu,
    /// Each block device that has a `queue/rotational` file, by name.
    pub disks: Vec<Disk>,
    /// The kernel command line.
    pub cmdline: Cmdline,
    /// Each file of `devices/system/cpu/vulnerabilities`, by name.
    pub vulnerabilities: Vec<Vuln>,
    /// The parameters of zswap.
    pub zswap: Zswap,
    /// The audit facts that need no privilege.
    pub audit: Audit,
    /// A module of `/sys/module` is loaded: `kvm_pvm`.
    pub kvm_pvm_loaded: bool,
}

/// The facts of this host.
///
/// The count of the audit rules comes from the audit netlink of this host;
/// [`read_at`] does not ask it.
pub fn read() -> HostFacts {
    let mut f = read_at(&Roots::host());
    f.audit.read_rules();
    f
}

/// The facts under the roots `roots`, with no audit netlink.
pub fn read_at(roots: &Roots) -> HostFacts {
    let cmdline = Cmdline::read(&roots.proc);
    HostFacts {
        cpu: Cpu::read(&roots.proc),
        disks: Disk::read_all(&roots.sys),
        audit: Audit::read(&roots.proc, &cmdline),
        cmdline,
        vulnerabilities: Vuln::read_all(&roots.sys),
        zswap: Zswap::read(&roots.sys),
        kvm_pvm_loaded: roots.sys.join("module/kvm_pvm").is_dir(),
    }
}

/// The text of a small file, with no end of line; `None` where it is
/// missing or not readable.
pub(crate) fn text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

impl HostFacts {
    /// The PVM readiness of this host: [`ready::Readiness::of`].
    pub fn pvm(&self) -> Readiness {
        Readiness::of(self)
    }

    /// Each fact as a row, in a fixed order.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = self.cpu.rows();
        for d in &self.disks {
            rows.push(d.row());
        }
        rows.extend(self.cmdline.rows());
        rows.extend(self.vulnerabilities.iter().map(Vuln::row));
        rows.extend(self.zswap.rows());
        rows.extend(self.audit.rows());
        rows.push(self.pvm().row());
        rows
    }
}
