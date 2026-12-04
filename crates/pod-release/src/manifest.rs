//! The manifest of a target of podos: `TARGET-artifact.json` of a release of
//! podos, schema `podos-artifact-1` (`kernels/README.md` of podos, "The
//! manifest of each Linux target"). It names each file of the target (a
//! kernel, a library, its config) with its role, its release asset, its
//! size and its SHA-256. The manifest of a hypervisor or an emulator of
//! podos, `NAME-ARCH-artifact.json` (`hypervisors/README.md` of podos,
//! "Manifests"), has the same schema with the fields of a build
//! ([`Kind::Build`]).
//!
//! The caller pins the manifest: [`read`] takes the SHA-256 of the manifest
//! from the caller (from `SHA256SUMS` after its bundle verified, or from the
//! notes of the release) and refuses other bytes before it parses them. A
//! file of the manifest is checked by its descriptor: no link, a regular
//! file, its size, and a SHA-256 that streams over at most its size and
//! one byte more. The launcher gets the checked file, never a path that it
//! must open again: [`Manifest::open`] gives the descriptor of the checked
//! file; [`Manifest::stage`] copies the file while it hashes it into a
//! private directory of the caller.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::Digest;

use crate::{Error, hex};

/// The schema id of the manifest of a target of podos.
pub const SCHEMA: &str = "podos-artifact-1";

/// The most bytes of a manifest that [`load`] reads.
pub const MOST: u64 = 1 << 20;

/// The manifest of one target of podos. A field that this reader does not
/// know is refused, at each level (call C1195): a new field of podos comes
/// with a new release of this crate.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// [`SCHEMA`].
    pub schema: String,
    /// The target, as `tcg-arm64`, `lkl` or `qemu-pcid`.
    pub target: String,
    pub description: String,
    /// The kernel release (`uname -r`) of a kernel; the tag of the podos
    /// release of a build.
    pub release: String,
    /// The kernel `ARCH` of a kernel; the host architecture of a build
    /// (`amd64`, `arm64`).
    pub arch: String,
    /// The upstream version of a build. A kernel has none.
    #[serde(default)]
    pub version: Option<String>,
    pub files: Vec<Entry>,
    pub linking: Linking,
    /// The most CPUs of a kernel: a launcher refuses more. A build has none.
    #[serde(default)]
    pub vcpus_max: Option<u32>,
    /// The tuning of a kernel. A build has none.
    #[serde(default)]
    pub tuning: Option<Tuning>,
    /// The modes of a User-Mode Linux target.
    #[serde(default)]
    pub uml: Option<Uml>,
    /// The upstream repository of a build from a pinned commit (`r64m`,
    /// `arm64emu-user`).
    #[serde(default)]
    pub upstream: Option<String>,
    /// The upstream commit of that build: 40 lowercase hex digits.
    #[serde(default)]
    pub commit: Option<String>,
    /// The `build-flags:` line of the BUILDINFO of that build.
    #[serde(default)]
    pub build_flags: Option<String>,
}

/// The kind of a manifest, by its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A kernel target: `vcpus_max` and `tuning`, no `version`.
    Kernel,
    /// A hypervisor or an emulator: `version`, linking `static`, the roles
    /// of a build.
    Build,
}

/// One file of the target.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub role: Role,
    /// The name of the release asset: a plain file name.
    pub asset: String,
    pub size: u64,
    /// 64 lowercase hex digits.
    pub sha256: String,
    /// The regular files of an archive of the role `binary`, sorted, each
    /// a relative path (`./bin/qemu-img`). Another role has none.
    #[serde(default)]
    pub members: Option<Vec<String>>,
}

/// The role of a file of the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The boot image, or the program of a User-Mode Linux target.
    Kernel,
    /// The `vmlinux` beside the boot image.
    KernelElf,
    Kconfig,
    /// A `.deb` package.
    Package,
    Buildinfo,
    /// A static library (`liblkl.a`).
    Library,
    /// An archive of headers.
    Headers,
    /// A `.tar.gz` of static executables of a build ([`Entry::members`]).
    Binary,
    /// The firmware archive of QEMU.
    Data,
    /// A text file of the inputs of the link of a build.
    Components,
    /// A text file of the objects that the link of a build took.
    Linked,
    /// A source archive, its signature, or a patch of a variant.
    Source,
}

impl Role {
    /// `true` for a role of the manifest of a build.
    pub fn of_build(self) -> bool {
        matches!(self, Role::Binary | Role::Data | Role::Components | Role::Linked | Role::Source | Role::Buildinfo)
    }

    /// `true` for a role of the manifest of a kernel.
    pub fn of_kernel(self) -> bool {
        !matches!(self, Role::Binary | Role::Data | Role::Components | Role::Linked | Role::Source)
    }
}

/// How the files of the target link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Linking {
    /// A static program or library that runs on the host.
    Static,
    /// A kernel image.
    None,
}

/// The built-in tuning of the kernel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tuning {
    /// `CONFIG_HZ`.
    pub hz: u32,
    /// The default TCP congestion control.
    pub tcp_cc: String,
    pub zswap_compressor: String,
    pub zswap_default_on: bool,
}

/// The user-space modes of a User-Mode Linux target.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Uml {
    pub modes: Vec<String>,
    pub default_mode: String,
    /// The line that the kernel writes in its log, with `{mode}` and
    /// `{ncpus}`.
    pub mode_line: String,
    pub seccomp_note: String,
}

/// `bytes`, the manifest, when their SHA-256 is `pin`: parsed and checked
/// ([`Manifest::check`]). Other bytes are refused before they are parsed.
pub fn read(bytes: &[u8], pin: &[u8; 32]) -> Result<Manifest, Error> {
    let got = crate::sha256(bytes);
    if &got != pin {
        return Err(Error::Refused(format!(
            "the SHA-256 of the manifest is {}, not the pinned {}",
            hex(&got),
            hex(pin)
        )));
    }
    let manifest: Manifest =
        serde_json::from_slice(bytes).map_err(|e| Error::Refused(format!("the manifest is not {SCHEMA}: {e}")))?;
    manifest.check().map_err(Error::Refused)?;
    Ok(manifest)
}

/// The manifest in the file `path` (no link, at most [`MOST`] bytes), when
/// its SHA-256 is `pin`.
pub fn load(path: &Path, pin: &[u8; 32]) -> Result<Manifest, Error> {
    let shown = path.display().to_string();
    let mut file = open_plain(path, &shown)?;
    let mut bytes = Vec::new();
    (&mut file).take(MOST + 1).read_to_end(&mut bytes).map_err(|e| Error::Unavailable(format!("{shown}: {e}")))?;
    if bytes.len() as u64 > MOST {
        return Err(Error::Refused(format!("{shown} is longer than {MOST} bytes")));
    }
    read(&bytes, pin)
}

/// A file of the manifest, checked, with its descriptor at its start.
#[derive(Debug)]
pub struct Opened {
    pub entry: Entry,
    pub file: File,
}

/// A file of the manifest, copied and checked into a private directory.
#[derive(Debug)]
pub struct Staged {
    pub entry: Entry,
    /// The copy: in the directory of the caller, which only this user can
    /// write.
    pub path: PathBuf,
    /// The copy, open for reading, at its start.
    pub file: File,
}

impl Manifest {
    /// The rules of the schema: its id, a target, at least one file, each
    /// asset a plain file name that does not start with `.` and that no
    /// other file has, each SHA-256 of 64 lowercase hex digits, and the
    /// rules of its kind ([`Manifest::kind`]).
    pub fn check(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!("the manifest has the schema {:?}, not {SCHEMA}", self.schema));
        }
        if !crate::index::plain_name(&self.target) {
            return Err(format!("the target {:?} is not a name", self.target));
        }
        if !crate::index::plain_name(&self.arch) {
            return Err(format!("the arch {:?} is not a name", self.arch));
        }
        if self.files.is_empty() {
            return Err("the manifest names no file".into());
        }
        let kind = self.kind();
        match kind {
            Kind::Kernel => self.check_kernel()?,
            Kind::Build => self.check_build()?,
        }
        for (at, entry) in self.files.iter().enumerate() {
            let name = &entry.asset;
            if !crate::index::plain_name(name) || name.starts_with('.') {
                return Err(format!("the asset {name:?} is not a plain file name"));
            }
            if self.files[..at].iter().any(|e| &e.asset == name) {
                return Err(format!("the manifest names {name} twice"));
            }
            if !crate::lower_hex(&entry.sha256, 64..=64) {
                return Err(format!("the SHA-256 of {name} is not 64 lowercase hex digits"));
            }
            let fits = match kind {
                Kind::Kernel => entry.role.of_kernel(),
                Kind::Build => entry.role.of_build(),
            };
            if !fits {
                return Err(format!("the role {:?} of {name} is not a role of a {kind:?} manifest", entry.role));
            }
            check_members(entry)?;
        }
        Ok(())
    }

    /// [`Kind::Build`] when the manifest has a `version`, else
    /// [`Kind::Kernel`].
    pub fn kind(&self) -> Kind {
        if self.version.is_some() { Kind::Build } else { Kind::Kernel }
    }

    /// A kernel: at least one CPU, a tuning, and no field of a build.
    fn check_kernel(&self) -> Result<(), String> {
        if self.vcpus_max.unwrap_or(0) == 0 {
            return Err("the manifest gives no CPU".into());
        }
        if self.tuning.is_none() {
            return Err("the manifest of a kernel gives no tuning".into());
        }
        if self.upstream.is_some() || self.commit.is_some() || self.build_flags.is_some() {
            return Err("the manifest of a kernel has a field of a build".into());
        }
        Ok(())
    }

    /// A build: a version, linking `static`, no field of a kernel, and
    /// `upstream`, `commit` and `build_flags` all three or none.
    fn check_build(&self) -> Result<(), String> {
        if self.version.as_deref().is_none_or(|v| !crate::index::plain_name(v)) {
            return Err(format!("the version {:?} is not a name", self.version));
        }
        if self.linking != Linking::Static {
            return Err(format!("the linking of a build is {:?}, not static", self.linking));
        }
        if self.vcpus_max.is_some() || self.tuning.is_some() || self.uml.is_some() {
            return Err("the manifest of a build has a field of a kernel".into());
        }
        match (&self.upstream, &self.commit, &self.build_flags) {
            (None, None, None) => Ok(()),
            (Some(upstream), Some(commit), Some(_)) => {
                if !upstream.starts_with("https://") || upstream.chars().any(|c| c.is_control() || c == ' ') {
                    return Err(format!("the upstream {upstream:?} is not an https:// URL"));
                }
                if !crate::lower_hex(commit, 40..=40) {
                    return Err(format!("the commit {commit:?} is not 40 lowercase hex digits"));
                }
                Ok(())
            }
            _ => Err("the manifest of a build has not all of upstream, commit and build_flags".into()),
        }
    }

    /// The file whose release asset is `asset`.
    pub fn file(&self, asset: &str) -> Option<&Entry> {
        self.files.iter().find(|e| e.asset == asset)
    }

    /// Each file of the role `role`, in the order of the manifest.
    pub fn of_role(&self, role: Role) -> impl Iterator<Item = &Entry> {
        self.files.iter().filter(move |e| e.role == role)
    }

    fn entry(&self, asset: &str) -> Result<&Entry, Error> {
        self.file(asset).ok_or_else(|| Error::Refused(format!("the manifest of {} names no {asset:?}", self.target)))
    }

    /// The file `asset` in `dir`, checked by its descriptor: no link, a
    /// regular file, its size and its SHA-256. The descriptor is at the
    /// start of the file. A process that can write the file can still change
    /// its bytes after the check: for a directory that another user or
    /// process can write, use [`Manifest::stage`].
    pub fn open(&self, dir: &Path, asset: &str) -> Result<Opened, Error> {
        let entry = self.entry(asset)?;
        let mut file = open_entry(dir, entry)?;
        stream(&mut file, None, entry)?;
        file.seek(SeekFrom::Start(0)).map_err(|e| Error::Unavailable(format!("{asset}: {e}")))?;
        Ok(Opened { entry: entry.clone(), file })
    }

    /// The file `asset` in `dir`, copied into `into` as it is hashed, and
    /// checked: `into` is made a private directory of this user (mode
    /// 0700), the copy is written as `.ASSET.part` with mode 0600, and a
    /// rename gives it its name after the check. The copy of a static
    /// program (role `kernel`, linking `static`) gets mode 0500, another
    /// copy mode 0400. A failure leaves no copy.
    pub fn stage(&self, dir: &Path, asset: &str, into: &Path) -> Result<Staged, Error> {
        let entry = self.entry(asset)?;
        let mut from = open_entry(dir, entry)?;
        let cant = |e: std::io::Error| Error::CantWrite(format!("{}: {e}", into.display()));
        pod_core::files::private_dir(into).map_err(cant)?;
        let part = into.join(format!(".{asset}.part"));
        let path = into.join(asset);
        match std::fs::remove_file(&part) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(cant(e)),
            _ => {}
        }
        let mut to = pod_core::files::create_new_private(&part).map_err(cant)?;
        let copied = stream(&mut from, Some(&mut to), entry).and_then(|()| to.sync_all().map_err(cant));
        if let Err(e) = copied {
            drop(to);
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let program = entry.role == Role::Kernel && self.linking == Linking::Static;
            let mode = if program { 0o500 } else { 0o400 };
            to.set_permissions(std::fs::Permissions::from_mode(mode)).map_err(cant)?;
        }
        drop(to);
        std::fs::rename(&part, &path).map_err(cant)?;
        crate::keep::sync_dir(&path);
        let file = File::open(&path).map_err(cant)?;
        Ok(Staged { entry: entry.clone(), path, file })
    }
}

/// The members of `entry`: a list for the role `binary` alone, not empty,
/// sorted with no name twice, each a relative path (after one `./`) of
/// plain parts.
fn check_members(entry: &Entry) -> Result<(), String> {
    let name = &entry.asset;
    let Some(members) = &entry.members else {
        if entry.role == Role::Binary {
            return Err(format!("the binary {name} has no members"));
        }
        return Ok(());
    };
    if entry.role != Role::Binary {
        return Err(format!("{name} has members, but its role is not binary"));
    }
    if members.is_empty() {
        return Err(format!("the binary {name} has no members"));
    }
    if let Some(bad) = members.iter().find(|m| !crate::plain_path(m.strip_prefix("./").unwrap_or(m))) {
        return Err(format!("the member {bad:?} of {name} is not a relative path"));
    }
    if members.windows(2).any(|w| w[0] >= w[1]) {
        return Err(format!("the members of {name} are not sorted, or name a file twice"));
    }
    Ok(())
}

/// The file of `entry` in `dir`: no link, a regular file of its size.
fn open_entry(dir: &Path, entry: &Entry) -> Result<File, Error> {
    let file = open_plain(&dir.join(&entry.asset), &entry.asset)?;
    let len = file.metadata().map_err(|e| Error::Unavailable(format!("{}: {e}", entry.asset)))?.len();
    if len != entry.size {
        return Err(Error::Refused(format!("{} has {len} bytes, not the {} of the manifest", entry.asset, entry.size)));
    }
    Ok(file)
}

/// `path` opened for reading: no link at its last part, and a regular file.
/// It does not wait for the writer of a FIFO.
fn open_plain(path: &Path, shown: &str) -> Result<File, Error> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(Error::Refused(format!("{shown} is a link")));
    }
    let file = options.open(path).map_err(|e| {
        #[cfg(unix)]
        if e.raw_os_error() == Some(libc::ELOOP) {
            return Error::Refused(format!("{shown} is a link"));
        }
        let why = format!("{shown}: {e}");
        if e.kind() == std::io::ErrorKind::NotFound { Error::NotFound(why) } else { Error::Unavailable(why) }
    })?;
    let meta = file.metadata().map_err(|e| Error::Unavailable(format!("{shown}: {e}")))?;
    if !meta.is_file() {
        return Err(Error::Refused(format!("{shown} is not a regular file")));
    }
    Ok(file)
}

/// The bytes of `from`, at most the size of `entry` and one byte more,
/// hashed (and written to `to`): the size and the SHA-256 of `entry`.
fn stream(from: &mut File, mut to: Option<&mut File>, entry: &Entry) -> Result<(), Error> {
    let name = &entry.asset;
    let mut hash = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut seen = 0u64;
    let mut limited = from.take(entry.size.saturating_add(1));
    loop {
        let n = match limited.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::Unavailable(format!("{name}: {e}"))),
        };
        seen += n as u64;
        if seen > entry.size {
            return Err(Error::Refused(format!("{name} is longer than the {} bytes of the manifest", entry.size)));
        }
        hash.update(&buf[..n]);
        if let Some(to) = to.as_deref_mut() {
            to.write_all(&buf[..n]).map_err(|e| Error::CantWrite(format!("the copy of {name}: {e}")))?;
        }
    }
    if seen != entry.size {
        return Err(Error::Refused(format!("{name} has {seen} bytes, not the {} of the manifest", entry.size)));
    }
    let got = hex(&hash.finalize());
    if got != entry.sha256 {
        return Err(Error::Refused(format!("the SHA-256 of {name} is {got}, not {}", entry.sha256)));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
