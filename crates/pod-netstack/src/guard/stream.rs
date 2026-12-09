//! The frames of QEMU on a byte stream, and a pump that filters them.
//!
//! QEMU sends each frame of a `-netdev stream` or `socket` and of a
//! `filter-redirector` chardev as a 4-byte length in network order and the
//! frame (with `vnet_hdr_support` off). [`pump`] reads the frames of the
//! guest from one stream, gives each one to a verdict, and writes each frame
//! that passes to the other stream. It blocks: a caller runs it on a thread
//! of its own. A frame that drops goes nowhere, so the guest sees a packet
//! loss, as on a firewall that drops.

use std::io::{self, Read, Write};

use super::{Reason, Verdict};

/// The largest frame that QEMU sends on a stream (`NET_BUFSIZE`).
pub const MAX_FRAME: usize = 4096 + 65536;

/// Read one frame into `buf`. Ok(false) at the end of the stream before a
/// frame; an end in a frame is an error.
pub fn read_frame(r: &mut impl Read, buf: &mut Vec<u8>) -> io::Result<bool> {
    let mut len = [0u8; 4];
    let mut got = 0;
    while got < len.len() {
        match r.read(&mut len[got..]) {
            Ok(0) if got == 0 => return Ok(false),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a frame of {len} bytes is larger than {MAX_FRAME} bytes"),
        ));
    }
    buf.resize(len, 0);
    r.read_exact(buf)?;
    Ok(true)
}

/// Write one frame with its length.
pub fn write_frame(w: &mut impl Write, frame: &[u8]) -> io::Result<()> {
    let len = u32::try_from(frame.len())
        .ok()
        .filter(|n| *n as usize <= MAX_FRAME)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the frame is too large"))?;
    let mut out = Vec::with_capacity(4 + frame.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(frame);
    w.write_all(&out)
}

/// The frames that a pump moved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PumpStats {
    pub passed: u64,
    pub dns: u64,
    pub dropped: u64,
}

/// Move the frames of `from` to `to` until `from` ends. Each frame goes to
/// `decide`; a [`Verdict::Pass`] and a [`Verdict::Dns`] go to `to`, and
/// `on_drop` sees each frame that drops with its reason.
pub fn pump(
    mut from: impl Read,
    mut to: impl Write,
    mut decide: impl FnMut(&[u8]) -> Verdict,
    mut on_drop: impl FnMut(&[u8], Reason),
) -> io::Result<PumpStats> {
    let mut stats = PumpStats::default();
    let mut buf = Vec::with_capacity(2048);
    while read_frame(&mut from, &mut buf)? {
        match decide(&buf) {
            Verdict::Pass => stats.passed += 1,
            Verdict::Dns => stats.dns += 1,
            Verdict::Drop(reason) => {
                stats.dropped += 1;
                on_drop(&buf, reason);
                continue;
            }
        }
        write_frame(&mut to, &buf)?;
        to.flush()?;
    }
    Ok(stats)
}

/// Take one connection of QEMU on each listener (the `outdev` and the
/// `indev` chardev of a `filter-redirector`), then [`pump`] the frames of
/// the guest from the first to the second. QEMU connects to both at its
/// start, so the order of the accepts does not matter.
#[cfg(unix)]
pub fn serve(
    outdev: &std::os::unix::net::UnixListener,
    indev: &std::os::unix::net::UnixListener,
    decide: impl FnMut(&[u8]) -> Verdict,
    on_drop: impl FnMut(&[u8], Reason),
) -> io::Result<PumpStats> {
    let (from, _) = outdev.accept()?;
    let (to, _) = indev.accept()?;
    pump(from, to, decide, on_drop)
}

#[cfg(all(test, unix))]
mod tests;
