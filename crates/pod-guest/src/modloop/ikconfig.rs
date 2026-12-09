//! The config of a standalone kernel file: the `IKCONFIG` of a bzImage, of
//! an arm64 Image, of a gzip, xz or zstd kernel, or of an ELF kernel. The
//! kernel keeps its config as a gzip blob between the marks `IKCFG_ST` and
//! `IKCFG_ED` (`CONFIG_IKCONFIG=y`). The host reads the blob as data and
//! never runs the kernel.
//!
//! A bzImage holds its payload at the offset of its setup header; the
//! payload is compressed (gzip, xz or zstd), so it is decoded first. An
//! arm64 Image holds the blob in clear text. Each decode is bounded.

use std::borrow::Cow;
use std::io::Read;
use std::path::Path;

use pod_core::{Failure, Stage};

use super::Fault;
use crate::Result;

/// The ceiling of a kernel file, and of a kernel decompressed.
pub const MAX_KERNEL: u64 = 256 << 20;
/// The ceiling of a config, compressed and decompressed.
pub const MAX_CONFIG: u64 = 16 << 20;

const START: &[u8] = b"IKCFG_ST";
const END: &[u8] = b"IKCFG_ED";

/// The config text of the kernel file at `path`, as [`kernel_config`].
pub fn kernel_config_file(path: &Path) -> Result<Option<String>> {
    let shown = path.display().to_string();
    let file = std::fs::File::open(path).map_err(|e| Failure::io(Stage::Host, format!("open {shown}"), e))?;
    let mut bytes = Vec::new();
    file.take(MAX_KERNEL + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Failure::io(Stage::Host, format!("read {shown}"), e))?;
    if bytes.len() as u64 > MAX_KERNEL {
        return Err(Fault::KernelTooLarge { limit: MAX_KERNEL }.into());
    }
    Ok(kernel_config(&bytes)?)
}

/// The config text of the kernel file `bytes`: `None` when the kernel has
/// no `IKCONFIG`. A kernel whose blob is cut short or is not gzip, a
/// payload that does not decode, and a payload that is lzma, lz4 or
/// bzip2 are faults.
pub fn kernel_config(bytes: &[u8]) -> std::result::Result<Option<String>, Fault> {
    let (image, decode_error) = payload(bytes)?;
    let found = find_config(&image)?;
    match (found, decode_error) {
        (Some(text), _) => Ok(Some(text)),
        // The payload stopped early and the blob is not in what came.
        (None, Some(why)) => Err(bad(why)),
        (None, None) => Ok(None),
    }
}

fn bad(why: impl Into<String>) -> Fault {
    Fault::Kernel { why: why.into() }
}

/// The bytes that hold the blob: the decoded payload of a bzImage, the
/// decoded file of a compressed kernel, or the file itself. The second
/// value is the error of a decoder that stopped after it gave bytes: a
/// stream with trailing data still has its blob.
fn payload(bytes: &[u8]) -> std::result::Result<(Cow<'_, [u8]>, Option<String>), Fault> {
    let stream = if bytes.get(0x202..0x206) == Some(b"HdrS") { bzimage_payload(bytes)? } else { bytes };
    match decode(stream)? {
        Some((out, err)) => Ok((Cow::Owned(out), err)),
        None => Ok((Cow::Borrowed(stream), None)),
    }
}

/// The compressed payload of a bzImage: the setup sectors, then the offset
/// and length of the setup header (protocol 2.08).
fn bzimage_payload(b: &[u8]) -> std::result::Result<&[u8], Fault> {
    let word = |at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize);
    let version = b.get(0x206..0x208).map(|w| u16::from_le_bytes([w[0], w[1]]));
    if version.is_none_or(|v| v < 0x208) {
        return Err(bad("a bzImage older than boot protocol 2.08 has no payload fields"));
    }
    let sects = match b[0x1f1] {
        0 => 4,
        n => n as usize,
    };
    let (Some(offset), Some(length)) = (word(0x248), word(0x24c)) else {
        return Err(bad("a bzImage cut inside its setup header"));
    };
    let start = (sects + 1) * 512 + offset;
    start
        .checked_add(length)
        .and_then(|end| b.get(start..end))
        .ok_or_else(|| bad("the payload of the bzImage is outside the file"))
}

/// The decoded bytes of `stream` by its magic, with the error of a decoder
/// that stopped late; `None` for a stream that is not compressed.
#[allow(clippy::type_complexity)]
fn decode(stream: &[u8]) -> std::result::Result<Option<(Vec<u8>, Option<String>)>, Fault> {
    let input = std::io::Cursor::new(stream);
    let reader: Box<dyn Read + '_> = if stream.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::GzDecoder::new(input))
    } else if stream.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) {
        // The xz reader owns its input.
        Box::new(xz4rust::XzReader::new(std::io::Cursor::new(stream.to_vec())))
    } else if stream.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Box::new(ruzstd::decoding::StreamingDecoder::new(input).map_err(|e| bad(format!("zstd payload: {e}")))?)
    } else if stream.starts_with(&[0x5d, 0, 0]) {
        return Err(bad("an lzma payload is not supported"));
    } else if stream.starts_with(&[0x02, 0x21, 0x4c, 0x18]) || stream.starts_with(&[0x04, 0x22, 0x4d, 0x18]) {
        return Err(bad("an lz4 payload is not supported"));
    } else if stream.starts_with(b"BZh") {
        return Err(bad("a bzip2 payload is not supported"));
    } else if stream.starts_with(&[0x89, b'L', b'Z', b'O']) {
        return Err(bad("an lzo payload is not supported"));
    } else {
        return Ok(None);
    };
    let mut out = Vec::new();
    let err =
        reader.take(MAX_KERNEL + 1).read_to_end(&mut out).err().map(|e| format!("the payload does not decode: {e}"));
    if out.len() as u64 > MAX_KERNEL {
        return Err(Fault::KernelTooLarge { limit: MAX_KERNEL });
    }
    Ok(Some((out, err)))
}

/// The config in the blob between the marks, `None` with no start mark.
fn find_config(image: &[u8]) -> std::result::Result<Option<String>, Fault> {
    let mut starts = Vec::new();
    let mut from = 0;
    while let Some(at) = find(&image[from..], START) {
        starts.push(from + at + START.len());
        from += at + START.len();
    }
    if starts.is_empty() {
        return Ok(None);
    }
    // The text of the mark can appear in other data: the blob is the one
    // that starts with the gzip magic.
    let Some(&start) = starts.iter().find(|&&s| image[s..].starts_with(&[0x1f, 0x8b])) else {
        return Err(bad("the data after IKCFG_ST is not gzip"));
    };
    let Some(len) = find(&image[start..], END) else {
        return Err(bad("the blob after IKCFG_ST has no IKCFG_ED: it is cut short"));
    };
    if len as u64 > MAX_CONFIG {
        return Err(Fault::KernelTooLarge { limit: MAX_CONFIG });
    }
    let mut text = Vec::new();
    flate2::read::GzDecoder::new(&image[start..start + len])
        .take(MAX_CONFIG + 1)
        .read_to_end(&mut text)
        .map_err(|e| bad(format!("the IKCONFIG blob does not decode: {e}")))?;
    if text.len() as u64 > MAX_CONFIG {
        return Err(Fault::KernelTooLarge { limit: MAX_CONFIG });
    }
    String::from_utf8(text).map(Some).map_err(|_| bad("the IKCONFIG text is not UTF-8"))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}
