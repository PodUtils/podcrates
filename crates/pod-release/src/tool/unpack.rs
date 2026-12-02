//! The members of a checked asset into the new directory: each member
//! with mode 0600 while it is written, its SHA-256 checked, then mode
//! 0755. Only the pinned members leave the archive, each one a regular
//! file at the path of its pin; the reading stops after the last one.

use std::io::{self, BufReader, Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use super::download::create;
use super::{Asset, Member, Pack};
use crate::{Error, hex};

/// The SHA-256 of a stream, in lowercase hex.
pub(super) fn sha256_of(mut input: impl Read) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 << 10];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(&hash.finalize()));
        }
        hash.update(&buf[..n]);
    }
}

/// The reader of a decoder that refuses more than `left` bytes.
struct Bounded<R> {
    inner: R,
    left: u64,
    max: u64,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(out)?;
        self.left = self.left.checked_sub(n as u64).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, format!("it decompresses to more than {} bytes", self.max))
        })?;
        Ok(n)
    }
}

/// Each member of `asset` from the checked file `part` into `new`.
pub(super) fn members(asset: &Asset, part: &Path, new: &Path, max: u64) -> Result<(), Error> {
    let cant_write = |path: &Path, e: io::Error| Error::CantWrite(format!("{}: {e}", path.display()));
    std::fs::create_dir(new).map_err(|e| cant_write(new, e))?;
    if asset.pack == Pack::File {
        // The SHA-256 of the asset is the pin of its one member.
        let dest = new.join(&asset.members[0].path);
        std::fs::rename(part, &dest).map_err(|e| cant_write(&dest, e))?;
        return executable(&dest).map_err(|e| cant_write(&dest, e));
    }
    let refused = |e: io::Error| Error::Refused(format!("the archive: {e}"));
    let file = std::fs::File::open(part).map_err(|e| cant_write(part, e))?;
    let input = BufReader::new(file);
    let decoded: Box<dyn Read> = match asset.pack {
        Pack::File => unreachable!("a file has no archive"),
        Pack::TarGz => Box::new(flate2::read::MultiGzDecoder::new(input)),
        Pack::TarXz => Box::new(xz4rust::XzReader::new(input)),
        Pack::TarBz2 => Box::new(bzip2::read::MultiBzDecoder::new(input)),
    };
    let mut archive = tar::Archive::new(Bounded { inner: decoded, left: max, max });
    let mut found = vec![false; asset.members.len()];
    for entry in archive.entries().map_err(refused)? {
        let mut entry = entry.map_err(refused)?;
        let path = plain(&entry.path_bytes());
        let Some(at) = asset.members.iter().position(|m| m.path.as_bytes() == path.as_slice()) else {
            continue;
        };
        let member = &asset.members[at];
        if found[at] {
            return Err(Error::Refused(format!("the archive holds {} twice", member.path)));
        }
        if !entry.header().entry_type().is_file() {
            return Err(Error::Refused(format!("{} in the archive is not a regular file", member.path)));
        }
        write(&mut entry, member, new)?;
        found[at] = true;
        if found.iter().all(|f| *f) {
            return Ok(());
        }
    }
    let missing: Vec<&str> =
        asset.members.iter().zip(&found).filter(|(_, f)| !**f).map(|(m, _)| m.path.as_str()).collect();
    Err(Error::Refused(format!("the archive holds no {}", missing.join(", "))))
}

/// The path of an entry with no `./` before it and no `/` after it.
fn plain(path: &[u8]) -> Vec<u8> {
    let mut path = path;
    while let Some(rest) = path.strip_prefix(b"./") {
        path = rest;
    }
    path.strip_suffix(b"/").unwrap_or(path).to_vec()
}

/// One member into `new`, checked, then executable.
fn write(entry: &mut impl Read, member: &Member, new: &Path) -> Result<(), Error> {
    let dest = new.join(&member.path);
    let cant_write = |e: io::Error| Error::CantWrite(format!("{}: {e}", dest.display()));
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(cant_write)?;
    }
    let mut file = create(&dest).map_err(cant_write)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 << 10];
    loop {
        let n = entry.read(&mut buf).map_err(|e| Error::Refused(format!("the archive: {}: {e}", member.path)))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(cant_write)?;
    }
    file.sync_all().map_err(cant_write)?;
    let sum = hex(&hash.finalize());
    if sum != member.sha256 {
        return Err(Error::Refused(format!("{} has SHA-256 {sum}, not the pin {}", member.path, member.sha256)));
    }
    executable(&dest).map_err(cant_write)
}

/// Mode 0755: after the check of the SHA-256 alone.
fn executable(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
