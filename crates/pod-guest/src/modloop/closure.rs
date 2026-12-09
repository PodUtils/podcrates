//! The closure of a driver list over the texts of a module tree: the
//! `modules.dep` of a release, its `modules.builtin` and its kernel config,
//! read from any file system or archive. The modloop ([`super::modules`])
//! takes its set by the same rules.
//!
//! A driver is a module when `modules.dep` lists it, built in when
//! `modules.builtin` lists it or the config sets its symbol to `y`, and
//! missing otherwise. The closure gives the modules to load (each
//! dependency before its dependents, each module once), the drivers that
//! are built in, and each missing driver with what needs it and its config
//! symbol.

use std::collections::{HashMap, HashSet};

use super::Fault;
use super::table::{Table, name_of};

/// The config symbol of a driver, without `CONFIG_`, for the drivers that
/// a guest of podvm needs and their dependencies.
pub fn symbol(name: &str) -> Option<&'static str> {
    Some(match name.replace('-', "_").as_str() {
        "virtio" | "virtio_ring" => "VIRTIO",
        "virtio_pci" => "VIRTIO_PCI",
        "virtio_mmio" => "VIRTIO_MMIO",
        "virtio_blk" => "VIRTIO_BLK",
        "virtio_scsi" => "SCSI_VIRTIO",
        "virtio_net" => "VIRTIO_NET",
        "virtio_console" => "VIRTIO_CONSOLE",
        "virtiofs" => "VIRTIO_FS",
        "vmw_vsock_virtio_transport" => "VIRTIO_VSOCKETS",
        "net_failover" => "NET_FAILOVER",
        "failover" => "FAILOVER",
        "ext4" => "EXT4_FS",
        "jbd2" => "JBD2",
        "mbcache" => "FS_MBCACHE",
        "crc16" => "CRC16",
        "crc32c_generic" => "CRYPTO_CRC32C",
        "overlay" => "OVERLAY_FS",
        "squashfs" => "SQUASHFS",
        "fuse" => "FUSE_FS",
        "loop" => "BLK_DEV_LOOP",
        "tun" => "TUN",
        "9pnet" => "NET_9P",
        "9pnet_virtio" => "NET_9P_VIRTIO",
        "9p" => "9P_FS",
        "erofs" => "EROFS_FS",
        "vsock" => "VSOCKETS",
        "8250" => "SERIAL_8250",
        _ => return None,
    })
}

/// The drivers that a guest of podvm needs from its kernel, by the names of
/// [`symbol`].
pub const GUEST_DRIVERS: [&str; 11] = [
    "9p",
    "9pnet_virtio",
    "virtiofs",
    "overlay",
    "fuse",
    "ext4",
    "erofs",
    "virtio_blk",
    "virtio_net",
    "virtio_console",
    "vsock",
];

/// `CONFIG_X=V` as `X` to `V`, and `# CONFIG_X is not set` as `X` to `n`.
fn parse_config(text: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for l in text.lines().map(str::trim) {
        if let Some((k, v)) = l.strip_prefix("CONFIG_").and_then(|l| l.split_once('=')) {
            m.insert(k.to_string(), v.to_string());
        } else if let Some(k) = l.strip_prefix("# CONFIG_").and_then(|l| l.strip_suffix(" is not set")) {
            m.insert(k.to_string(), "n".to_string());
        }
    }
    m
}

/// One driver of a list: its name, what needs it, and whether the list
/// can do without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    /// The name of the module (`virtio_blk`); a `-` is a `_`.
    pub name: String,
    /// What needs the driver, for the words of a missing driver.
    pub by: String,
    /// An optional driver is loaded when it is a module, and is not
    /// missing when the kernel does not have it.
    pub optional: bool,
    /// The config symbol without `CONFIG_`; `None` takes [`symbol`].
    pub symbol: Option<String>,
}

impl Want {
    /// A driver that `by` needs.
    pub fn need(name: &str, by: &str) -> Want {
        Want { name: name.to_string(), by: by.to_string(), optional: false, symbol: None }
    }

    /// A driver that `by` uses when the kernel has it.
    pub fn optional(name: &str, by: &str) -> Want {
        Want { optional: true, ..Want::need(name, by) }
    }

    /// This want with the config symbol `symbol` (without `CONFIG_`).
    pub fn with_symbol(mut self, symbol: &str) -> Want {
        self.symbol = Some(symbol.to_string());
        self
    }

    fn symbol(&self) -> Option<&str> {
        self.symbol.as_deref().or_else(|| symbol(&self.name))
    }
}

/// Where a driver is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Have {
    /// A module, by its path from the directory of the release.
    Module(String),
    /// Built in: no file and no load.
    Builtin,
    Missing,
}

/// One module to load: its name and its path from the directory of the
/// release, as `modules.dep` gives it (with its suffix).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Load {
    pub name: String,
    pub path: String,
}

/// A driver that the kernel does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub name: String,
    /// What needs it: the `by` of each want of the name, once each.
    pub by: Vec<String>,
    /// Its config symbol without `CONFIG_`, when it is known.
    pub symbol: Option<String>,
    /// The value of the symbol in the config: `n` when the config does
    /// not set it; `None` with no config or no symbol.
    pub config: Option<String>,
}

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)?;
        match (&self.symbol, self.config.as_deref()) {
            (Some(s), Some("n")) => write!(f, " (CONFIG_{s} is not set)")?,
            (Some(s), Some(v)) => write!(f, " (CONFIG_{s}={v})")?,
            (Some(s), None) => write!(f, " (CONFIG_{s})")?,
            (None, _) => {}
        }
        if !self.by.is_empty() {
            write!(f, " for {}", self.by.join(" and "))?;
        }
        Ok(())
    }
}

/// The closure of a driver list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Closure {
    /// Each module once, in load order: each dependency before its
    /// dependents.
    pub load: Vec<Load>,
    /// The drivers of the list that the kernel has built in.
    pub builtin: Vec<String>,
    /// The drivers of the list that the kernel does not have, in the
    /// order of the list. An optional driver is never missing.
    pub missing: Vec<Missing>,
}

/// What the texts of one release tell of its drivers.
#[derive(Debug)]
pub struct Tree {
    pub(crate) table: Table,
    builtin: HashSet<String>,
    /// `CONFIG_X=V` as `X` to `V`, and `# CONFIG_X is not set` as `X` to
    /// `n`, when the caller gives a config.
    config: Option<HashMap<String, String>>,
}

impl Tree {
    /// The tree of the text of `modules.dep`, of `modules.builtin` and of
    /// the kernel config (`/boot/config-RELEASE`), the two last optional.
    pub fn parse(dep: &str, builtin: Option<&str>, config: Option<&str>) -> Result<Tree, Fault> {
        let table = Table::parse(dep)?;
        let builtin = builtin
            .map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).map(name_of).collect())
            .unwrap_or_default();
        Ok(Tree { table, builtin, config: config.map(parse_config) })
    }

    /// The tree of a kernel config alone, for a kernel with no
    /// `modules.dep` (the `IKCONFIG` of [`super::kernel_config`]). A
    /// symbol set to `y` is [`Have::Builtin`]. A symbol set to `m` needs
    /// the module tree of the release: here it is [`Have::Missing`], and
    /// [`Tree::config`] gives `m`.
    pub fn from_config(config: &str) -> Tree {
        Tree { table: Table::default(), builtin: HashSet::new(), config: Some(parse_config(config)) }
    }

    /// Where each driver of [`GUEST_DRIVERS`] is.
    pub fn guest_drivers(&self) -> Vec<(&'static str, Have)> {
        GUEST_DRIVERS.iter().map(|&n| (n, self.have(n))).collect()
    }

    /// The value of `CONFIG_<symbol>`: `n` when the config does not set
    /// it, `None` when the caller gave no config.
    pub fn config(&self, symbol: &str) -> Option<&str> {
        let c = self.config.as_ref()?;
        Some(c.get(symbol).map_or("n", String::as_str))
    }

    /// Where the driver `name` is, with the config symbol of [`symbol`].
    pub fn have(&self, name: &str) -> Have {
        match self.find(name, symbol(name)) {
            Found::Module(i) => Have::Module(self.table.paths[i].clone()),
            Found::Builtin => Have::Builtin,
            Found::Missing => Have::Missing,
        }
    }

    fn find(&self, name: &str, symbol: Option<&str>) -> Found {
        let name = name.replace('-', "_");
        if let Some(&i) = self.table.by_name.get(&name) {
            Found::Module(i)
        } else if self.builtin.contains(&name) || symbol.and_then(|s| self.config(s)) == Some("y") {
            Found::Builtin
        } else {
            Found::Missing
        }
    }

    /// The closure of `wants`. The one error is a dependency loop in
    /// `modules.dep` ([`Fault::Loop`]); a missing driver is in
    /// [`Closure::missing`].
    pub fn closure(&self, wants: &[Want]) -> Result<Closure, Fault> {
        self.plan(wants).map(|(_, closure)| closure)
    }

    /// [`Tree::closure`] with the index of each module of
    /// [`Closure::load`] in the table, for the modloop.
    pub(crate) fn plan(&self, wants: &[Want]) -> Result<(Vec<usize>, Closure), Fault> {
        let mut out = Closure::default();
        let mut roots = Vec::new();
        for want in wants {
            let name = want.name.replace('-', "_");
            match self.find(&name, want.symbol()) {
                Found::Module(i) => roots.push(i),
                Found::Builtin => {
                    if !out.builtin.contains(&name) {
                        out.builtin.push(name);
                    }
                }
                Found::Missing if want.optional => {}
                Found::Missing => match out.missing.iter_mut().find(|m| m.name == name) {
                    Some(m) => {
                        if !m.by.contains(&want.by) {
                            m.by.push(want.by.clone());
                        }
                    }
                    None => {
                        let symbol = want.symbol().map(str::to_string);
                        let config = symbol.as_deref().and_then(|s| self.config(s)).map(str::to_string);
                        out.missing.push(Missing { name, by: vec![want.by.clone()], symbol, config });
                    }
                },
            }
        }
        let order = self.table.order(&roots)?;
        for &i in &order {
            let path = self.table.paths[i].clone();
            out.load.push(Load { name: name_of(&path), path });
        }
        Ok((order, out))
    }
}

enum Found {
    Module(usize),
    Builtin,
    Missing,
}

/// The closure of `wants` over the texts of one release: [`Tree::parse`],
/// then [`Tree::closure`].
pub fn closure(dep: &str, builtin: Option<&str>, config: Option<&str>, wants: &[Want]) -> Result<Closure, Fault> {
    Tree::parse(dep, builtin, config)?.closure(wants)
}
