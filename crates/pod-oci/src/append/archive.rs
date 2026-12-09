//! A layout as a tar archive: the entries of a layout only, and the same
//! bytes for the same layout.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use super::tarw::{self, Member};
use crate::error::{Class, Result, io, registry};
use crate::layout::allowed_entry;

/// The most bytes of one entry of an archive that [`unpack_archive`] takes.
const ENTRY_CEILING: u64 = 64 << 30;

/// Write the entries of the layout archive `archive` into the directory
/// `dir`. A name that [`allowed_entry`] does not take, and an entry that is
/// not a regular file, is a refusal, except the directories `blobs` and
/// `blobs/sha256`.
pub fn unpack_archive(archive: impl Read, dir: &Path) -> Result<()> {
    let refuse = |what: String| registry(Class::Policy, format!("the archive is not an OCI layout: {what}"));
    let mut ar = tar::Archive::new(archive);
    for entry in ar.entries().map_err(|e| io("the archive", e))? {
        let mut entry = entry.map_err(|e| io("the archive", e))?;
        let raw = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let name = raw.strip_prefix("./").unwrap_or(&raw).trim_end_matches('/').to_string();
        if entry.header().entry_type().is_dir() {
            if matches!(name.as_str(), "" | "blobs" | "blobs/sha256") {
                continue;
            }
            return Err(refuse(format!("the directory {raw:?}")));
        }
        if !entry.header().entry_type().is_file() || !allowed_entry(&name) {
            return Err(refuse(format!("the entry {raw:?}")));
        }
        if entry.size() > ENTRY_CEILING {
            return Err(refuse(format!("the entry {raw:?} is too large")));
        }
        let path = dir.join(&name);
        super::write_file(&path, |f| std::io::copy(&mut entry, f).map(|_| ()))?;
    }
    Ok(())
}

/// Write the layout directory `dir` as a tar archive to `out`: `oci-layout`,
/// `index.json`, then each blob by name. Owner 0:0, mtime 0, mode 0644. A
/// blob is streamed, not held in memory.
pub fn pack_layout(dir: &Path, out: &mut impl Write) -> Result<()> {
    let mut names = BTreeSet::new();
    let blobs = dir.join("blobs/sha256");
    for e in fs::read_dir(&blobs).map_err(|e| io(blobs.display(), e))? {
        let name = e.map_err(|e| io(blobs.display(), e))?.file_name().to_string_lossy().into_owned();
        if allowed_entry(&format!("blobs/sha256/{name}")) {
            names.insert(name);
        }
    }
    let sink = |e| io("the archive", e);
    let mut dirs = Vec::new();
    for path in ["blobs", "blobs/sha256"] {
        tarw::write(&mut dirs, &Member { path, mode: 0o755, flag: b'5', link: "", data: b"" })?;
    }
    let mut entries: Vec<(String, std::path::PathBuf)> =
        ["oci-layout", "index.json"].iter().map(|n| (n.to_string(), dir.join(n))).collect();
    let mut first = true;
    entries.extend(names.into_iter().map(|n| (format!("blobs/sha256/{n}"), blobs.join(&n))));
    for (name, path) in entries {
        if name.starts_with("blobs/") && std::mem::take(&mut first) {
            out.write_all(&dirs).map_err(sink)?;
        }
        let mut file = fs::File::open(&path).map_err(|e| io(path.display(), e))?;
        let size = file.metadata().map_err(|e| io(path.display(), e))?.len();
        let m = Member { path: &name, mode: 0o644, flag: b'0', link: "", data: b"" };
        out.write_all(&tarw::head(&m, size)?).map_err(sink)?;
        let copied = std::io::copy(&mut file, out).map_err(|e| io(path.display(), e))?;
        if copied != size {
            return Err(registry(Class::Protocol, format!("{}: the file changed while it was read", path.display())));
        }
        out.write_all(&vec![0u8; tarw::padding(size)]).map_err(sink)?;
    }
    let mut end = Vec::new();
    tarw::finish(&mut end);
    out.write_all(&end).map_err(sink)
}
