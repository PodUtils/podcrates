//! One asset into the partial file of the store: the source of the caller
//! first, then each URL in its order, the body streamed to the disk,
//! bounded by the pinned length, and hashed as it comes. The SHA-256 is
//! checked at the end, before a byte is unpacked. A break of the transfer
//! keeps the partial file; the next try resumes it with a `Range` request.

use std::io::{Read, Write};
use std::path::Path;

use pod_core::http1::{Span, parse_content_range};
use pod_proxy::client::{Request, Streamed};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;

use super::{Asset, Source};
use crate::fetch::{Fetcher, REDIRECTS, shown};
use crate::{Error, hex};

/// The asset from the source of the caller, else from the first URL that
/// gives it whole. Other bytes of the source or a failure of the store end
/// the tries; else the line names the failure of the source and of each
/// URL, and its class is `Refused` where a server gave other bytes.
pub(super) async fn any(
    fetcher: &Fetcher,
    asset: &Asset,
    source: Option<&dyn Source>,
    part: &Path,
    limits: &super::Limits,
) -> Result<(), Error> {
    let mut failures = Vec::new();
    if let Some(source) = source {
        match given(source, asset, part) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(e @ (Error::Refused(_) | Error::CantWrite(_))) => return Err(e),
            Err(e) => failures.push(e),
        }
    }
    for url in &asset.urls {
        match one(fetcher, asset, url, part, limits).await {
            Ok(()) => return Ok(()),
            Err(Error::CantWrite(why)) => return Err(Error::CantWrite(why)),
            Err(e) => {
                // A refusal of the bytes ends the partial file; the next URL
                // resumes a break, as the pin holds each byte.
                if matches!(e, Error::Refused(_)) {
                    let _ = std::fs::remove_file(part);
                }
                failures.push(e);
            }
        }
    }
    let text = failures.iter().map(Error::why).collect::<Vec<_>>().join("; ");
    let refused = failures.iter().any(|e| matches!(e, Error::Refused(_)));
    Err(match failures.pop() {
        _ if refused => Error::Refused(text),
        Some(Error::NotFound(_)) => Error::NotFound(text),
        Some(Error::Config(_)) => Error::Config(text),
        _ => Error::Unavailable(text),
    })
}

/// The asset from `url` into `part`. A partial file of an earlier break,
/// shorter than the pinned length, is resumed with `Range: bytes=N-`: a
/// `206` from byte N continues it, a `200` starts it again. Each byte, old
/// and new, goes into the SHA-256 of the pin.
async fn one(fetcher: &Fetcher, asset: &Asset, url: &str, part: &Path, limits: &super::Limits) -> Result<(), Error> {
    let at = shown(url);
    if fetcher.https_only && !url.starts_with("https://") {
        return Err(Error::Config(format!("{at}: not an https:// URL")));
    }
    let pinned = asset.bytes;
    let cant_write = |e: std::io::Error| Error::CantWrite(format!("{}: {e}", part.display()));
    let mut from = kept(part, pinned).map_err(cant_write)?;
    let mut answer = get(fetcher, url, from, limits).await?;
    if answer.status == 416 && from > 0 {
        // The server has no byte past the partial file: start again.
        std::fs::remove_file(part).map_err(cant_write)?;
        from = 0;
        answer = get(fetcher, url, 0, limits).await?;
    }
    let last = shown(&answer.url).to_string();
    let last = if last.is_empty() { at.to_string() } else { last };
    let from = match answer.status {
        200 => 0,
        206 if from > 0 => {
            range_holds(&answer, from, pinned).map_err(|why| Error::Refused(format!("{last}: {why}")))?;
            from
        }
        404 => return Err(Error::NotFound(format!("{last}: not found (HTTP 404)"))),
        status => {
            let reason = pod_core::text::one_line(&answer.reason);
            return Err(Error::Unavailable(format!("{last}: HTTP {status} {reason}")));
        }
    };
    if let Some(length) = answer.header("content-length").and_then(|v| v.trim().parse::<u64>().ok())
        && length != pinned - from
    {
        let why = match from {
            0 => format!("the server gives {length} bytes, not the pinned {pinned}"),
            _ => format!(
                "the server gives {length} bytes from byte {from}, not {} of the pinned {pinned}",
                pinned - from
            ),
        };
        return Err(Error::Refused(format!("{last}: {why}")));
    }
    let (mut file, mut hash) = match from {
        0 => {
            let _ = std::fs::remove_file(part);
            (create(part).map_err(cant_write)?, Sha256::new())
        }
        _ => resume(part, from).map_err(cant_write)?,
    };
    let mut got = from;
    let mut buf = vec![0u8; 256 << 10];
    loop {
        let n = answer.read(&mut buf).await.map_err(|e| {
            Error::Unavailable(format!("{last}: the transfer stopped after {got} of {pinned} bytes: {e}"))
        })?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > pinned {
            return Err(Error::Refused(format!("{last}: the server gives more than the pinned {pinned} bytes")));
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(cant_write)?;
    }
    if got != pinned {
        return Err(Error::Unavailable(format!("{last}: the transfer ended after {got} of {pinned} bytes")));
    }
    // A full disk can show at the flush of the last pages.
    file.sync_all().map_err(cant_write)?;
    let sum = hex(&hash.finalize());
    if sum != asset.sha256 {
        return Err(Error::Refused(format!("{last}: the asset has SHA-256 {sum}, not the pin {}", asset.sha256)));
    }
    Ok(())
}

/// The bytes of `source` into `part`, through the file `.STEM.given`: a
/// regular file of the pinned length and SHA-256 replaces the partial
/// file. `Ok(false)`: the source gives no bytes.
fn given(source: &dyn Source, asset: &Asset, part: &Path) -> Result<bool, Error> {
    let into = part.with_extension("given");
    let cant_write = |e: std::io::Error| Error::CantWrite(format!("{}: {e}", into.display()));
    // A rest of a call that stopped (a kill) before its cleanup.
    match std::fs::remove_file(&into) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(cant_write(e)),
        _ => {}
    }
    let got = match source.give(asset, &into) {
        Ok(true) => check_given(asset, &into).and_then(|()| std::fs::rename(&into, part).map_err(cant_write)),
        Ok(false) => {
            let _ = std::fs::remove_file(&into);
            return Ok(false);
        }
        Err(why) => Err(Error::Unavailable(format!("the source of the caller: {}", pod_core::text::one_line(&why)))),
    };
    let _ = std::fs::remove_file(&into);
    got.map(|()| true)
}

/// The file of the source holds the pin: a regular file, not a link, of
/// the pinned length and SHA-256. It gets mode 0600 before the check.
fn check_given(asset: &Asset, into: &Path) -> Result<(), Error> {
    let refused = |why: String| Error::Refused(format!("the source of the caller: {why}"));
    let meta = std::fs::symlink_metadata(into).map_err(|e| refused(format!("it gives no file: {e}")))?;
    if !meta.is_file() {
        return Err(refused("it gives no regular file".to_string()));
    }
    if meta.len() != asset.bytes {
        return Err(refused(format!("it gives {} bytes, not the pinned {}", meta.len(), asset.bytes)));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
    let cant_read = |e: std::io::Error| Error::CantWrite(format!("{}: {e}", into.display()));
    let file = options.open(into).map_err(cant_read)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(cant_read)?;
    }
    let sum = super::unpack::sha256_of(&file).map_err(cant_read)?;
    if sum != asset.sha256 {
        return Err(refused(format!("the asset has SHA-256 {sum}, not the pin {}", asset.sha256)));
    }
    Ok(())
}

/// The GET of `url`, from byte `from` when it is not 0.
async fn get(fetcher: &Fetcher, url: &str, from: u64, limits: &super::Limits) -> Result<Streamed, Error> {
    let mut request = Request::new("GET", url)
        .header("Accept", "application/octet-stream")
        .redirects(REDIRECTS)
        .timeout(limits.head)
        .body_idle(limits.idle);
    if from > 0 {
        request = request.header("Range", format!("bytes={from}-"));
    }
    fetcher.client.send_streamed(request).await.map_err(|e| Error::Unavailable(e.chain()))
}

/// The length of the partial file when a resume can continue it: a regular
/// file with at least one byte and fewer than `pinned`. Another file at the
/// name is removed, and the fetch starts at byte 0.
fn kept(part: &Path, pinned: u64) -> std::io::Result<u64> {
    match std::fs::symlink_metadata(part) {
        Ok(m) if m.is_file() && m.len() > 0 && m.len() < pinned => Ok(m.len()),
        Ok(_) => std::fs::remove_file(part).map(|()| 0),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

/// The `Content-Range` of a `206` gives the bytes from `from` to the end
/// of the pinned length, and no other size.
fn range_holds(answer: &Streamed, from: u64, pinned: u64) -> Result<(), String> {
    let value = answer.header("content-range").unwrap_or_default();
    match parse_content_range(value) {
        Some(Span { start, end: Some(end), total })
            if start == from && end.checked_add(1) == Some(pinned) && total.is_none_or(|t| t == pinned) =>
        {
            Ok(())
        }
        _ => Err(format!(
            "the server answers the range from byte {from} with Content-Range \"{}\", not bytes {from}-{}/{pinned}",
            pod_core::text::one_line(value),
            pinned - 1
        )),
    }
}

/// The partial file of an earlier break, open at its end, and the SHA-256
/// of its `from` bytes.
fn resume(part: &Path, from: u64) -> std::io::Result<(std::fs::File, Sha256)> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    // The name holds a regular file: a link put there since the check is
    // not followed.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
    let mut file = options.open(part)?;
    let mut hash = Sha256::new();
    let mut have = 0u64;
    let mut buf = vec![0u8; 256 << 10];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        have += n as u64;
        hash.update(&buf[..n]);
    }
    if have != from {
        return Err(std::io::Error::other(format!("the partial file has {have} bytes, not {from}")));
    }
    Ok((file, hash))
}

/// A new file that only the user can read and write.
pub(super) fn create(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
