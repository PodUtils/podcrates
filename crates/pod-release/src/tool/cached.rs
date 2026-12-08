//! [`Tool::cached`]: a cached tool taken by length and mode.

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use super::{How, Installed, Member, Tool, dir_of};

/// A directory that another user can change (or that is not a directory)
/// cannot vouch for its files.
#[cfg(unix)]
fn closed(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.mode() & 0o022 == 0)
}

/// With no mode bits to read, no directory vouches for its files: the
/// caller fetches, and `fetch` checks each member by its SHA-256.
#[cfg(not(unix))]
fn closed(_path: &Path) -> bool {
    false
}

/// `member` is a regular file of its pinned length with mode 0755.
#[cfg(unix)]
fn holds(dir: &Path, member: &Member) -> bool {
    let Some(bytes) = member.bytes else { return false };
    std::fs::symlink_metadata(dir.join(&member.path))
        .is_ok_and(|m| m.is_file() && m.len() == bytes && m.permissions().mode() & 0o7777 == 0o755)
}

/// With no mode bits, no member is taken as it is (see [`closed`]).
#[cfg(not(unix))]
fn holds(_dir: &Path, _member: &Member) -> bool {
    false
}

impl Tool {
    /// The directory of the members for `arch` in `store`, with no hash and
    /// no request, or `None` where the caller must call [`fetch`](super::fetch).
    ///
    /// [`fetch`](super::fetch) names a directory only after the check of
    /// each member, so a member of its pinned length and mode 0755 in a
    /// directory that no other user can change is the member that was
    /// checked. Each member needs a pinned length ([`Member::bytes`]). A
    /// missing member, another length or mode, a symbolic link, or a store
    /// that group or others can write gives `None`.
    /// [`Installed::verify`] is the full check.
    pub fn cached(&self, store: &Path, arch: &str) -> Option<Installed> {
        self.check().ok()?;
        let assets = self.of_arch(arch);
        if assets.is_empty() {
            return None;
        }
        let members: Vec<Member> = assets.iter().flat_map(|a| a.members.iter().cloned()).collect();
        let home = store.join(&self.name);
        let dir = home.join(dir_of(&assets, &self.version));
        if !(closed(&home) && closed(&dir) && members.iter().all(|m| holds(&dir, m))) {
            return None;
        }
        Some(Installed { dir, how: How::Cached, name: format!("{} {}", self.name, self.version), members })
    }
}
