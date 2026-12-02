//! The bytes of a module file of a module tree, decompressed by its
//! suffix on the host, so that the guest kernel needs no decompressor.
//! Each read is bounded twice: the file, and the bytes that it
//! decompresses to.

use std::io::Read;
use std::path::Path;

use pod_core::{Failure, Stage};

use super::Fault;
use crate::Result;

/// The ceiling of the bytes of one module, in the file and decompressed.
pub const MAX_MODULE: u64 = 64 << 20;

/// The bytes of the module file `path` (`.ko`, `.ko.gz`, `.ko.xz` or
/// `.ko.zst`), decompressed, at most [`MAX_MODULE`] each way.
pub fn read_module(path: &Path) -> Result<Vec<u8>> {
    read_module_within(path, MAX_MODULE)
}

/// [`read_module`] with the ceiling `max`.
pub fn read_module_within(path: &Path, max: u64) -> Result<Vec<u8>> {
    let shown = path.display().to_string();
    let file = std::fs::File::open(path).map_err(|e| Failure::io(Stage::Host, format!("open {shown}"), e))?;
    let mut raw = Vec::new();
    file.take(max.saturating_add(1))
        .read_to_end(&mut raw)
        .map_err(|e| Failure::io(Stage::Host, format!("read {shown}"), e))?;
    if raw.len() as u64 > max {
        return Err(Fault::ModuleTooLarge { path: shown, limit: max }.into());
    }
    Ok(decompress(&shown, raw, max)?)
}

/// The bytes of a module of the name `name` from the bytes `raw` of its
/// file: decompressed by the suffix of `name`, at most `max`. A name with
/// no suffix of a compressor gives `raw`.
pub fn decompress(name: &str, raw: Vec<u8>, max: u64) -> std::result::Result<Vec<u8>, Fault> {
    let bad = |why: String| Fault::Module { path: name.to_string(), why };
    let input = std::io::Cursor::new(raw);
    let reader: Box<dyn Read> = if name.ends_with(".ko.gz") {
        Box::new(flate2::read::MultiGzDecoder::new(input))
    } else if name.ends_with(".ko.xz") {
        Box::new(xz4rust::XzReader::new(input))
    } else if name.ends_with(".ko.zst") {
        Box::new(ruzstd::decoding::StreamingDecoder::new(input).map_err(|e| bad(e.to_string()))?)
    } else {
        let raw = input.into_inner();
        if raw.len() as u64 > max {
            return Err(Fault::ModuleTooLarge { path: name.to_string(), limit: max });
        }
        return Ok(raw);
    };
    let mut out = Vec::new();
    reader.take(max.saturating_add(1)).read_to_end(&mut out).map_err(|e| bad(e.to_string()))?;
    if out.len() as u64 > max {
        return Err(Fault::ModuleTooLarge { path: name.to_string(), limit: max });
    }
    Ok(out)
}
