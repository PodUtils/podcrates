//! One asset into the partial file of the store: each URL in its order,
//! the body streamed to the disk, bounded by the pinned length, and hashed
//! as it comes. The SHA-256 is checked at the end, before a byte is
//! unpacked.

use std::io::Write;
use std::path::Path;

use pod_proxy::client::Request;
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;

use super::Asset;
use crate::fetch::{Fetcher, REDIRECTS, shown};
use crate::{Error, hex};

/// The asset from the first URL that gives it whole. A failure of the
/// store ends the tries; else the line names the failure of each URL, and
/// its class is `Refused` where a server gave other bytes.
pub(super) async fn any(fetcher: &Fetcher, asset: &Asset, part: &Path, limits: &super::Limits) -> Result<(), Error> {
    let mut failures = Vec::new();
    for url in &asset.urls {
        let _ = std::fs::remove_file(part);
        match one(fetcher, asset, url, part, limits).await {
            Ok(()) => return Ok(()),
            Err(Error::CantWrite(why)) => return Err(Error::CantWrite(why)),
            Err(e) => failures.push(e),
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

/// The asset from `url` into `part`.
async fn one(fetcher: &Fetcher, asset: &Asset, url: &str, part: &Path, limits: &super::Limits) -> Result<(), Error> {
    let at = shown(url);
    if fetcher.https_only && !url.starts_with("https://") {
        return Err(Error::Config(format!("{at}: not an https:// URL")));
    }
    let request = Request::new("GET", url)
        .header("Accept", "application/octet-stream")
        .redirects(REDIRECTS)
        .timeout(limits.head)
        .body_idle(limits.idle);
    let mut answer = fetcher.client.send_streamed(request).await.map_err(|e| Error::Unavailable(e.chain()))?;
    let last = shown(&answer.url).to_string();
    let last = if last.is_empty() { at.to_string() } else { last };
    match answer.status {
        200 => {}
        404 => return Err(Error::NotFound(format!("{last}: not found (HTTP 404)"))),
        status => {
            let reason = pod_core::text::one_line(&answer.reason);
            return Err(Error::Unavailable(format!("{last}: HTTP {status} {reason}")));
        }
    }
    let pinned = asset.bytes;
    if let Some(length) = answer.header("content-length").and_then(|v| v.trim().parse::<u64>().ok())
        && length != pinned
    {
        return Err(Error::Refused(format!("{last}: the server gives {length} bytes, not the pinned {pinned}")));
    }
    let cant_write = |e: std::io::Error| Error::CantWrite(format!("{}: {e}", part.display()));
    let mut file = create(part).map_err(cant_write)?;
    let mut hash = Sha256::new();
    let mut got = 0u64;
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

/// A new file that only the user can read and write.
pub(super) fn create(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
