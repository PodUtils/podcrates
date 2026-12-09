//! The pinned fetch of a static tool that a project runs (feature `fetch`):
//! gVisor's `runsc` for podvm, a static `mkfs.erofs`, a static QEMU.
//!
//! The caller pins each part ([`Tool`]): for each architecture one
//! [`Asset`] or more (the files of one bundle) with its URLs (the publisher's release first, then a mirror
//! such as an asset of a release of PodUtils), its SHA-256 and its length,
//! its form ([`Pack`]), and each [`Member`] that the store keeps, with its
//! SHA-256. [`fetch`] gives the directory of the members:
//!
//! 1. A cached directory whose members each hold their pinned SHA-256 is
//!    used as it is: no request goes out.
//! 2. Else the caller takes the lock of the tool in the store, and checks
//!    again: another caller can have fetched it in the meantime.
//! 3. A [`Source`] of the caller ([`fetch_from`]) gives the bytes first,
//!    checked as the bytes of a URL; a source that gives no bytes hands
//!    over to the URLs, and other bytes end the fetch (call C1230). Else
//!    the asset streams through the caller's `pod_proxy::Client` into a
//!    partial file, bounded by its pinned length. Its SHA-256 is checked
//!    before a byte of it is unpacked. A break of the transfer keeps the
//!    partial file: the next URL, or the next call, resumes it with
//!    `Range: bytes=N-`; a `200` starts it again.
//! 4. Each member goes into a new directory with mode 0600; its SHA-256 is
//!    checked before it gets mode 0755. Each asset of the architecture
//!    goes into the same new directory, in its order. The new directory
//!    then takes its name with one rename, after the last member. Another failure removes the partial file and
//!    the new directory: no executable file stays of a failed fetch.
//!
//! [`Installed::verify`] checks each member again: the check before each
//! first exec of a run, for a caller that does not call [`fetch`] in the
//! same run. Each failure is one line that names the tool and says the
//! cause: the network or the proxy (`Unavailable`), a refusal of the
//! server or a hash mismatch (`NotFound`, `Refused`), the store or a full
//! disk (`CantWrite`).
//!
//! [`Tool::cached`] is the cheap check of a run that fetched the tool
//! before: it takes each member by its pinned length and mode 0755, with no
//! hash.
//!
//! The file work is blocking: a caller on a runtime of one thread waits for
//! it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pod_core::lock::{FileLock, Mode};

use crate::Error;
use crate::fetch::Fetcher;

mod cached;
mod download;
mod unpack;

#[cfg(test)]
mod tests;

/// The form of an asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pack {
    /// The asset is the one member.
    File,
    /// A tar archive in gzip.
    TarGz,
    /// A tar archive in xz.
    TarXz,
    /// A tar archive in bzip2 (gVisor's `gvisor.tar.bz2`).
    TarBz2,
}

/// A file that the store keeps: its path in the archive (for
/// [`Pack::File`], its name in the store) and its SHA-256.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub path: String,
    /// 64 lowercase hex digits.
    pub sha256: String,
    /// The length of the member. [`Tool::cached`] needs it.
    pub bytes: Option<u64>,
}

/// `path` without the `./` before it. The reader of the archive drops
/// the same prefix from each entry.
fn no_dot(mut path: &str) -> &str {
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    path
}

/// The asset of one architecture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    /// The architecture of the host, as `std::env::consts::ARCH` names it:
    /// `x86_64`, `aarch64`.
    pub arch: String,
    /// The URLs of the same bytes, tried in this order.
    pub urls: Vec<String>,
    /// The SHA-256 of the asset, 64 lowercase hex digits.
    pub sha256: String,
    /// The length of the asset.
    pub bytes: u64,
    pub pack: Pack,
    pub members: Vec<Member>,
}

impl Asset {
    /// A file that is its own member, named by the last part of `url`.
    pub fn file(arch: &str, url: &str, sha256: &str, bytes: u64) -> Asset {
        let name = crate::fetch::shown(url).rsplit('/').next().unwrap_or_default();
        let member = Member { path: name.to_string(), sha256: sha256.to_string(), bytes: Some(bytes) };
        Asset { members: vec![member], ..Asset::archive(arch, url, sha256, bytes, Pack::File) }
    }

    /// An archive; add each member that the store keeps with
    /// [`Asset::member`].
    pub fn archive(arch: &str, url: &str, sha256: &str, bytes: u64, pack: Pack) -> Asset {
        Asset {
            arch: arch.to_string(),
            urls: vec![url.to_string()],
            sha256: sha256.to_string(),
            bytes,
            pack,
            members: Vec::new(),
        }
    }

    /// A member of the archive and its SHA-256. A leading `./` of `path`
    /// is dropped: a tar writes a member with it or without it.
    pub fn member(mut self, path: &str, sha256: &str) -> Asset {
        self.members.push(Member { path: no_dot(path).to_string(), sha256: sha256.to_string(), bytes: None });
        self
    }

    /// A member of the archive with its SHA-256 and its length; `path`
    /// has the form of [`Asset::member`].
    pub fn member_sized(mut self, path: &str, sha256: &str, bytes: u64) -> Asset {
        self.members.push(Member { path: no_dot(path).to_string(), sha256: sha256.to_string(), bytes: Some(bytes) });
        self
    }

    /// One more URL of the same bytes, tried after the ones before it.
    pub fn mirror(mut self, url: &str) -> Asset {
        self.urls.push(url.to_string());
        self
    }

    /// The name of the directory of this asset in the store of its tool:
    /// the version and the first 16 digits of the SHA-256 of the asset.
    fn dir_name(&self, version: &str) -> String {
        format!("{version}-{}", &self.sha256[..16])
    }
}

/// The name of the directory of `assets` in the store of their tool: the
/// name of the one asset, else the version and the first 16 digits of the
/// SHA-256 of their pins, one line each, in their order.
fn dir_of(assets: &[&Asset], version: &str) -> String {
    match assets {
        [one] => one.dir_name(version),
        _ => {
            let pins: String = assets.iter().map(|a| format!("{}\n", a.sha256)).collect();
            format!("{version}-{}", &crate::hex(&crate::sha256(pins.as_bytes()))[..16])
        }
    }
}

/// A static tool and its pinned assets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    /// The name of its directory in the store, and of each message.
    pub name: String,
    /// The version that the pins hold: a part of the directory name.
    pub version: String,
    pub assets: Vec<Asset>,
}

/// A source of the bytes of an asset before its URLs: an authenticated
/// route of the caller (`gh release download`) or a local file. The call
/// is blocking, as the file work of the fetch.
pub trait Source: Sync {
    /// Writes the bytes of `asset` into the new file `into`, which does not
    /// exist. `Ok(true)`: the file is there, and the fetch checks its length
    /// and its SHA-256 as for a URL; other bytes end the fetch with
    /// `Refused` and no URL is tried. `Ok(false)`: no bytes; the URLs
    /// follow. `Err(why)`: the source failed; the URLs follow, and when
    /// they fail too, the line names `why`.
    fn give(&self, asset: &Asset, into: &Path) -> Result<bool, String>;
}

impl<F: Fn(&Asset, &Path) -> Result<bool, String> + Sync> Source for F {
    fn give(&self, asset: &Asset, into: &Path) -> Result<bool, String> {
        self(asset, into)
    }
}

/// The time limits of a fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The request and the head of the answer.
    pub head: Duration,
    /// The longest wait for the next bytes of the asset.
    pub idle: Duration,
    /// The longest wait for another caller that holds the lock of the tool.
    pub lock: Duration,
    /// The most bytes that an archive gives out of its decoder: a bound of
    /// a stream that decompresses to more than the disk holds.
    pub unpacked: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            head: Duration::from_secs(60),
            idle: Duration::from_secs(120),
            lock: Duration::from_secs(900),
            unpacked: 4 << 30,
        }
    }
}

/// How the directory came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// It was in the store and each member held its SHA-256.
    Cached,
    /// It was fetched now.
    Fetched,
    /// It was in the store and failed its check (the text says why); it
    /// was fetched again.
    Repaired(String),
}

/// The directory of the members of a tool in the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub dir: PathBuf,
    pub how: How,
    name: String,
    members: Vec<Member>,
}

impl Installed {
    /// The path of `member` in the store.
    pub fn path(&self, member: &str) -> PathBuf {
        self.dir.join(member)
    }

    /// The SHA-256 of each member again: the check before an exec.
    pub fn verify(&self) -> Result<(), Error> {
        check_dir(&self.dir, &self.members).map_err(|why| Error::Refused(format!("{}: {why}", self.name)))
    }
}

impl Tool {
    /// The directory of this tool for `arch` in `store`: `store/NAME/` and
    /// the name that a fetch gives to the directory of the assets of `arch`.
    /// It is a path only: the directory can be absent or incomplete. `None`
    /// when no asset is pinned for `arch`.
    pub fn dir_in(&self, store: &Path, arch: &str) -> Option<PathBuf> {
        let assets = self.of_arch(arch);
        if assets.is_empty() {
            return None;
        }
        Some(store.join(&self.name).join(dir_of(&assets, &self.version)))
    }

    pub fn new(name: &str, version: &str) -> Tool {
        Tool { name: name.to_string(), version: version.to_string(), assets: Vec::new() }
    }

    /// One more asset.
    pub fn asset(mut self, asset: Asset) -> Tool {
        self.assets.push(asset);
        self
    }

    /// The assets of `arch`, in their order: one directory holds the
    /// members of each.
    pub fn of_arch(&self, arch: &str) -> Vec<&Asset> {
        self.assets.iter().filter(|a| a.arch == arch).collect()
    }

    /// Each pin has its form: a plain name and version, URLs, a SHA-256 of
    /// 64 lowercase hex digits and no SHA-256 twice for one architecture,
    /// plain member paths with no repeat in the directory of the
    /// architecture, and for [`Pack::File`] one member with the SHA-256 of
    /// the asset.
    pub fn check(&self) -> Result<(), Error> {
        let bad = |why: String| Err(Error::Config(format!("the pins of {}: {why}", self.name)));
        if !crate::plain_path(&self.name) || self.name.contains('/') || self.name.starts_with('.') {
            return bad("the name is not a plain file name".to_string());
        }
        if !crate::plain_path(&self.version) || self.version.contains('/') {
            return bad(format!("the version {:?} is not a plain file name", self.version));
        }
        for (i, asset) in self.assets.iter().enumerate() {
            let arch = &asset.arch;
            let before: Vec<&Asset> = self.assets[..i].iter().filter(|a| &a.arch == arch).collect();
            if before.iter().any(|a| a.sha256 == asset.sha256) {
                return bad(format!("two assets for {arch} have the same SHA-256"));
            }
            if asset.urls.is_empty() {
                return bad(format!("no URL for {arch}"));
            }
            if !crate::lower_hex(&asset.sha256, 64..=64) {
                return bad(format!("the SHA-256 of the asset for {arch} is not 64 lowercase hex digits"));
            }
            if asset.members.is_empty() {
                return bad(format!("no member for {arch}"));
            }
            for (j, member) in asset.members.iter().enumerate() {
                if !crate::plain_path(&member.path) {
                    return bad(format!("the member {:?} for {arch} is not a plain relative path", member.path));
                }
                if !crate::lower_hex(&member.sha256, 64..=64) {
                    return bad(format!("the SHA-256 of {} for {arch} is not 64 lowercase hex digits", member.path));
                }
                let under = |a: &str, b: &str| a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'));
                let clash =
                    |o: &Member| o.path == member.path || under(&o.path, &member.path) || under(&member.path, &o.path);
                if asset.members[..j].iter().chain(before.iter().flat_map(|a| &a.members)).any(clash) {
                    return bad(format!("the member {} for {arch} is named twice or holds another", member.path));
                }
            }
            if asset.pack == Pack::File
                && (asset.members.len() != 1
                    || asset.members[0].sha256 != asset.sha256
                    || asset.members[0].path.contains('/'))
            {
                return bad(format!("a file for {arch} is its one member, a plain name with the SHA-256 of the asset"));
            }
        }
        Ok(())
    }
}

/// The members of `tool` for the architecture of this host in `store`,
/// fetched where they are not there or fail their check.
pub async fn fetch(fetcher: &Fetcher, tool: &Tool, store: &Path, limits: &Limits) -> Result<Installed, Error> {
    fetch_arch(fetcher, tool, std::env::consts::ARCH, store, limits).await
}

/// [`fetch`] for the architecture `arch`.
pub async fn fetch_arch(
    fetcher: &Fetcher,
    tool: &Tool,
    arch: &str,
    store: &Path,
    limits: &Limits,
) -> Result<Installed, Error> {
    fetch_any(fetcher, tool, arch, store, limits, None).await
}

/// [`fetch_arch`] that asks `source` for the bytes of the asset before its
/// URLs. A cached directory asks nothing.
pub async fn fetch_from(
    fetcher: &Fetcher,
    tool: &Tool,
    arch: &str,
    store: &Path,
    limits: &Limits,
    source: &dyn Source,
) -> Result<Installed, Error> {
    fetch_any(fetcher, tool, arch, store, limits, Some(source)).await
}

async fn fetch_any(
    fetcher: &Fetcher,
    tool: &Tool,
    arch: &str,
    store: &Path,
    limits: &Limits,
    source: Option<&dyn Source>,
) -> Result<Installed, Error> {
    tool.check()?;
    let name = format!("{} {}", tool.name, tool.version);
    let assets = tool.of_arch(arch);
    if assets.is_empty() {
        return Err(Error::Config(format!("{name}: no pinned asset for the architecture {arch}")));
    }
    let members: Vec<Member> = assets.iter().flat_map(|a| a.members.iter().cloned()).collect();
    let home = store.join(&tool.name);
    let stem = dir_of(&assets, &tool.version);
    let dir = home.join(&stem);
    let installed = |how| Installed { dir: dir.clone(), how, name: name.clone(), members: members.clone() };
    if check_dir(&dir, &members).is_ok() {
        return Ok(installed(How::Cached));
    }
    std::fs::create_dir_all(&home).map_err(|e| Error::CantWrite(format!("{name}: {}: {e}", home.display())))?;
    let _lock =
        lock(&home.join(".lock"), limits.lock).await.map_err(|why| Error::CantWrite(format!("{name}: {why}")))?;
    let how = match check_dir(&dir, &members) {
        Ok(()) => return Ok(installed(How::Cached)),
        Err(_) if !dir.exists() => How::Fetched,
        Err(why) => {
            std::fs::remove_dir_all(&dir).map_err(|e| Error::CantWrite(format!("{name}: {}: {e}", dir.display())))?;
            How::Repaired(why)
        }
    };
    let parts: Vec<PathBuf> =
        assets.iter().map(|a| home.join(format!(".{}.part", a.dir_name(&tool.version)))).collect();
    let new = home.join(format!(".{stem}.new"));
    let got = install(fetcher, &assets, source, &parts, &new, &dir, limits).await;
    // A new directory that did not take its name goes in each case. A
    // partial file goes after a success, a refusal of the bytes or a full
    // disk; else it stays when a break left bytes for a resume. A failure
    // here hides no failure of the fetch.
    let keep = !matches!(got, Ok(()) | Err(Error::Refused(_) | Error::CantWrite(_)));
    for part in &parts {
        if !(keep && std::fs::symlink_metadata(part).is_ok_and(|m| m.is_file() && m.len() > 0)) {
            let _ = std::fs::remove_file(part);
        }
    }
    let _ = std::fs::remove_dir_all(&new);
    got.map_err(|e| prefix(&name, e))?;
    Ok(installed(how))
}

/// The steps 3 and 4 under the lock: each asset, in its order, into the
/// one new directory, which takes its name after the last member.
async fn install(
    fetcher: &Fetcher,
    assets: &[&Asset],
    source: Option<&dyn Source>,
    parts: &[PathBuf],
    new: &Path,
    dir: &Path,
    limits: &Limits,
) -> Result<(), Error> {
    // A rest of a fetch that stopped (a kill) before its cleanup. A partial
    // file stays: the download resumes it, and the pin checks its bytes.
    let _ = std::fs::remove_dir_all(new);
    std::fs::create_dir(new).map_err(|e| Error::CantWrite(format!("{}: {e}", new.display())))?;
    for (asset, part) in assets.iter().zip(parts) {
        download::any(fetcher, asset, source, part, limits).await?;
        unpack::members(asset, part, new, limits.unpacked)?;
        // An archive that gave its members is of no more use.
        let _ = std::fs::remove_file(part);
    }
    std::fs::rename(new, dir).map_err(|e| Error::CantWrite(format!("{}: {e}", dir.display())))
}

/// `NAME: WHY` for each class of `error`.
fn prefix(name: &str, error: Error) -> Error {
    let with = |why: String| format!("{name}: {why}");
    match error {
        Error::Unavailable(why) => Error::Unavailable(with(why)),
        Error::NotFound(why) => Error::NotFound(with(why)),
        Error::Refused(why) => Error::Refused(with(why)),
        Error::CantWrite(why) => Error::CantWrite(with(why)),
        Error::Config(why) => Error::Config(with(why)),
    }
}

/// The lock of the tool in the store, waiting at most `bound` for another
/// caller, with no block of the runtime.
async fn lock(path: &Path, bound: Duration) -> Result<FileLock, String> {
    let deadline = tokio::time::Instant::now() + bound;
    loop {
        if let Some(lock) = FileLock::try_lock(path, Mode::Exclusive).map_err(|f| f.to_string())? {
            return Ok(lock);
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!(
                "{}: another process holds its lock, and it was not released within {} s",
                path.display(),
                bound.as_secs()
            ));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Each member of `dir` is a regular file with its pinned SHA-256.
fn check_dir(dir: &Path, members: &[Member]) -> Result<(), String> {
    for member in members {
        let path = dir.join(&member.path);
        let meta = std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !meta.is_file() {
            return Err(format!("{}: not a regular file", path.display()));
        }
        let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let got = unpack::sha256_of(file).map_err(|e| format!("{}: {e}", path.display()))?;
        if got != member.sha256 {
            return Err(format!("{} has SHA-256 {got}, not the pin {}", path.display(), member.sha256));
        }
    }
    Ok(())
}
