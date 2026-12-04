//! The directory of the evidence as a map of its files, and the seal of a
//! summary over them.

use std::collections::BTreeMap;
use std::path::Path;

use crate::Error;
use crate::manifest::Manifest;
use crate::record::{SUMMARY, SUMMARY_SCHEMA, Summary, Trial};

/// The most files of one directory of evidence.
pub const MOST_FILES: usize = 100_000;
/// The most bytes of all the files of one directory of evidence.
pub const MOST_BYTES: u64 = 1 << 30;

/// The files of a directory of evidence: the path with `/`, relative to the
/// directory, and the bytes.
pub type Files = BTreeMap<String, Vec<u8>>;

/// Read each regular file under `dir`. A link, a special file or a path
/// that is not UTF-8 is refused: the evidence is plain files.
pub fn load(dir: &Path) -> Result<Files, Error> {
    let mut files = Files::new();
    let mut total = 0u64;
    let mut todo = vec![(dir.to_path_buf(), String::new())];
    while let Some((at, prefix)) = todo.pop() {
        let read = std::fs::read_dir(&at).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::NotFound(pod_core::text::file_words(&at, &e)),
            _ => Error::Unavailable(pod_core::text::file_words(&at, &e)),
        })?;
        for entry in read {
            let entry = entry.map_err(|e| Error::Unavailable(pod_core::text::file_words(&at, &e)))?;
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                return Err(Error::Unavailable(format!("{}: the name is not UTF-8", path.display())));
            };
            let rel = format!("{prefix}{name}");
            let kind = entry.file_type().map_err(|e| Error::Unavailable(pod_core::text::file_words(&path, &e)))?;
            if kind.is_dir() {
                todo.push((path, format!("{rel}/")));
            } else if kind.is_file() {
                let bytes =
                    std::fs::read(&path).map_err(|e| Error::Unavailable(pod_core::text::file_words(&path, &e)))?;
                total += bytes.len() as u64;
                if files.len() >= MOST_FILES || total > MOST_BYTES {
                    return Err(Error::Unavailable(format!(
                        "{}: more than {MOST_FILES} files or {MOST_BYTES} bytes",
                        dir.display()
                    )));
                }
                files.insert(rel, bytes);
            } else {
                return Err(Error::Unavailable(format!("{}: not a regular file or a directory", path.display())));
            }
        }
    }
    Ok(files)
}

/// The JSON lines of `bytes`, each as a `T`. The error names the line.
pub fn lines<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<Vec<T>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "the file is not UTF-8".to_string())?;
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| serde_json::from_str(line).map_err(|e| format!("line {}: {e}", i + 1)))
        .collect()
}

/// The summary of `files` (with no summary) for the manifest of the bytes
/// `manifest` and its `trials`: the SHA-256 of the manifest and of each
/// file, and the cells.
pub fn seal(manifest: &[u8], m: &Manifest, files: &Files, trials: &[Trial]) -> Summary {
    Summary {
        schema: SUMMARY_SCHEMA.into(),
        name: m.name.clone(),
        manifest_sha256: crate::sha256_hex(manifest),
        files: files
            .iter()
            .filter(|(name, _)| name.as_str() != SUMMARY)
            .map(|(name, bytes)| (name.clone(), crate::sha256_hex(bytes)))
            .collect(),
        cells: crate::summary::cells(m, trials),
    }
}

/// The bytes of a summary in the directory.
pub fn summary_bytes(s: &Summary) -> Vec<u8> {
    let mut out = serde_json::to_vec_pretty(s).unwrap_or_default();
    out.push(b'\n');
    out
}
