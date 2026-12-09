//! The module set of a guest kernel from its modloop: the squashfs image of
//! `/lib/modules` that a distribution ships beside its kernel (Alpine's
//! `modloop-virt`). The guest cannot mount it when `squashfs.ko` is in the
//! image only, so the host reads it ([`crate::squashfs`]) and gives the guest
//! the modules that it needs, with a `modules.dep` of the set.
//!
//! [`modules`] takes the names of the modules, finds each one in the
//! `modules.dep` of the release, and adds each dependency, as `modprobe`
//! does: each module once, in load order (dependencies before dependents).
//! A name that the kernel has built in (`modules.builtin`) needs no file.
//!
//! A module tree on a file system (`/lib/modules/RELEASE` of an image)
//! takes the same closure from the texts of its release ([`closure`],
//! [`Tree`]), and [`read_module`] reads each module, decompressed.

mod closure;
mod file;
mod ikconfig;
mod table;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ikconfig;
#[cfg(test)]
mod tests_tree;

use std::io::{Read, Seek};

use pod_core::{Class, Failure, Stage};

use crate::Result;
use crate::squashfs::{self, Image, Kind};
pub use closure::{Closure, GUEST_DRIVERS, Have, Load, Missing, Tree, Want, closure, symbol};
pub use file::{MAX_MODULE, decompress, read_module, read_module_within};
pub use ikconfig::{MAX_CONFIG, MAX_KERNEL, kernel_config, kernel_config_file};
use table::is_part;
pub use table::{SUFFIXES, name_of};

/// The ceiling of the bytes of a module set, checked before a module is
/// read.
pub const MAX_SET: u64 = 256 << 20;

/// The places of the directory of a release, from the root of the image: a
/// modloop holds `modules/RELEASE`, a root file system `lib/modules/RELEASE`.
pub const RELEASE_DIRS: [&str; 2] = ["modules", "lib/modules"];

/// One module of a set: its path in `modules.dep`, its name, its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    /// The path from the directory of the release (`kernel/net/tun.ko`).
    pub path: String,
    /// The name of the module, with `_` for `-` (`tun`).
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The modules that a guest needs, with their dependencies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleSet {
    /// The kernel release, the name of the directory of the set.
    pub release: String,
    /// Each module once, in load order: each dependency before its
    /// dependents.
    pub modules: Vec<Module>,
    /// The names that the kernel has built in: no file and no load.
    pub builtin: Vec<String>,
    /// The `modules.dep` of the set, in the form of depmod: one line for
    /// each module, in load order.
    pub dep: String,
}

impl ModuleSet {
    /// The sum of the bytes of the modules.
    pub fn size(&self) -> u64 {
        self.modules.iter().map(|m| m.bytes.len() as u64).sum()
    }
}

/// Why a module set does not come from an image: the cause of the
/// [`Failure`] of [`modules`]. A fault of the image is a
/// [`squashfs::Fault`]. [`fault`] finds it in a failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A release that is not one part of a path, or whose directory or
    /// `modules.dep` the image does not hold.
    Release(String),
    /// A name that `modules.dep` does not list and that is not built in.
    Unknown(String),
    /// A line of `modules.dep` (from 1) that does not parse.
    Dep { line: usize, why: &'static str },
    /// A file of the release that is not UTF-8 text, by its path.
    NotText(String),
    /// A path of `modules.dep` that is not relative, or that has an empty
    /// part, `.` or `..`.
    Path(String),
    /// A dependency loop through this module.
    Loop(String),
    /// A set larger than its ceiling.
    TooLarge { size: u64, limit: u64 },
    /// A module file that does not decompress, by its path.
    Module { path: String, why: String },
    /// A module file, or its bytes decompressed, over the ceiling.
    ModuleTooLarge { path: String, limit: u64 },
    /// A kernel file whose payload or `IKCONFIG` blob cannot be read.
    Kernel { why: String },
    /// A kernel file, its payload decoded, or its config over the ceiling.
    KernelTooLarge { limit: u64 },
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Release(r) => write!(f, "no modules.dep of the release {r:?} in the image"),
            Fault::Unknown(name) => write!(f, "{name}: not a module of modules.dep, and not built in"),
            Fault::Dep { line, why } => write!(f, "modules.dep, line {line}: {why}"),
            Fault::NotText(path) => write!(f, "{path}: not UTF-8 text"),
            Fault::Path(path) => write!(f, "modules.dep names {path:?}, which is not a plain relative path"),
            Fault::Loop(path) => write!(f, "a dependency loop through {path}"),
            Fault::TooLarge { size, limit } => write!(f, "a set of {size} bytes, over the {limit}-byte ceiling"),
            Fault::Module { path, why } => write!(f, "{path}: the module does not decompress: {why}"),
            Fault::ModuleTooLarge { path, limit } => {
                write!(f, "{path}: more than the {limit}-byte ceiling of a module")
            }
            Fault::Kernel { why } => write!(f, "the kernel file: {why}"),
            Fault::KernelTooLarge { limit } => write!(f, "the kernel file: more than the {limit}-byte ceiling"),
        }
    }
}

impl std::error::Error for Fault {}

impl Fault {
    /// The failure of this fault: [`Class::Usage`] for a release name that
    /// is not one part, [`Class::NotFound`] for a release or a name that is
    /// not there, [`Class::Policy`] for the ceiling, [`Class::Protocol`] for
    /// a `modules.dep` that does not parse.
    pub fn failure(self) -> Failure {
        let class = match &self {
            Fault::Release(r) if !is_part(r) => Class::Usage,
            Fault::Release(_) | Fault::Unknown(_) => Class::NotFound,
            Fault::TooLarge { .. } | Fault::ModuleTooLarge { .. } | Fault::KernelTooLarge { .. } => Class::Policy,
            Fault::Dep { .. }
            | Fault::NotText(_)
            | Fault::Path(_)
            | Fault::Loop(_)
            | Fault::Module { .. }
            | Fault::Kernel { .. } => Class::Protocol,
        };
        Failure::caused(Stage::Host, class, format!("modules: {self}"), self)
    }
}

impl From<Fault> for Failure {
    fn from(f: Fault) -> Failure {
        f.failure()
    }
}

/// The [`Fault`] in the chain of `f`, when the set did not come.
pub fn fault(f: &Failure) -> Option<&Fault> {
    crate::cause_of(f)
}

/// The module set of `names` and of their dependencies, from the modloop
/// `modloop` of the kernel `kernel_release`. The image is read in place:
/// the superblock, the tables that the walk needs, `modules.dep`,
/// `modules.builtin` and the blocks of each module of the set.
pub fn modules<R, I>(modloop: R, kernel_release: &str, names: I) -> Result<ModuleSet>
where
    R: Read + Seek,
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    modules_within(modloop, kernel_release, names, MAX_SET)
}

/// [`modules`] with the ceiling `limit` of the set.
fn modules_within<R, I>(modloop: R, kernel_release: &str, names: I, limit: u64) -> Result<ModuleSet>
where
    R: Read + Seek,
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    if !is_part(kernel_release) {
        return Err(Fault::Release(kernel_release.to_string()).into());
    }
    let mut image = Image::open(modloop)?;
    let base = release_dir(&mut image, kernel_release)?;
    let dep =
        text(&mut image, &format!("{base}/modules.dep"))?.ok_or_else(|| Fault::Release(kernel_release.to_string()))?;
    let builtin = text(&mut image, &format!("{base}/modules.builtin"))?;
    let tree = Tree::parse(&dep, builtin.as_deref(), None)?;
    let wants: Vec<Want> = names.into_iter().map(|n| Want::need(n.as_ref(), "")).collect();
    let (order, set) = tree.plan(&wants)?;
    if let Some(m) = set.missing.first() {
        let given = wants.iter().find(|w| w.name.replace('-', "_") == m.name).map_or(&m.name, |w| &w.name);
        return Err(Fault::Unknown(given.clone()).into());
    }
    let table = &tree.table;
    let built = set.builtin;
    let mut files = Vec::with_capacity(order.len());
    let mut size = 0u64;
    for &i in &order {
        let file = image.file_at(&format!("{base}/{}", table.paths[i]))?;
        size = size.saturating_add(file.size());
        if size > limit {
            return Err(Fault::TooLarge { size, limit }.into());
        }
        files.push(file);
    }
    let mut modules = Vec::with_capacity(order.len());
    let mut dep = String::new();
    for (&i, file) in order.iter().zip(&files) {
        let path = &table.paths[i];
        dep.push_str(path);
        dep.push(':');
        for &d in &table.deps[i] {
            dep.push(' ');
            dep.push_str(&table.paths[d]);
        }
        dep.push('\n');
        modules.push(Module { path: path.clone(), name: name_of(path), bytes: image.read(file)? });
    }
    Ok(ModuleSet { release: kernel_release.to_string(), modules, builtin: built, dep })
}

/// The directory of the release: the first of [`RELEASE_DIRS`] that holds
/// it. A part of a place that is not there, or not a directory, sends the
/// search to the next place.
fn release_dir<R: Read + Seek>(image: &mut Image<R>, release: &str) -> Result<String> {
    for dir in RELEASE_DIRS {
        let path = format!("{dir}/{release}");
        match image.lookup(&path) {
            Ok(inode) if matches!(inode.kind, Kind::Directory(_)) => return Ok(path),
            Ok(_) => {}
            Err(e)
                if matches!(
                    squashfs::fault(&e),
                    Some(squashfs::Fault::Missing(_) | squashfs::Fault::NotADirectory(_))
                ) => {}
            Err(e) => return Err(e),
        }
    }
    Err(Fault::Release(release.to_string()).into())
}

/// The text of the file at `path`, or `None` when the image does not hold
/// it.
fn text<R: Read + Seek>(image: &mut Image<R>, path: &str) -> Result<Option<String>> {
    let file = match image.file_at(path) {
        Ok(file) => file,
        Err(e) if matches!(squashfs::fault(&e), Some(squashfs::Fault::Missing(_))) => return Ok(None),
        Err(e) => return Err(e),
    };
    let bytes = image.read(&file)?;
    String::from_utf8(bytes).map(Some).map_err(|_| Fault::NotText(path.to_string()).into())
}
