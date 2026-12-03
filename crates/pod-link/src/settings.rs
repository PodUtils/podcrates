//! The settings of one end of a link, and their limits.

use std::fmt;
use std::time::Duration;

use crate::frame::MAX_RECORD;

/// The credit that each end has for each new stream and for the link
/// before the first `WINDOW` frame: 16 KiB. It is part of the protocol.
pub const INITIAL_WINDOW: u32 = 16 << 10;

/// The smallest window that a setting can give: [`INITIAL_WINDOW`].
pub const MIN_WINDOW: u32 = INITIAL_WINDOW;

/// The largest window of a stream or of the link: 8 MiB.
pub const MAX_WINDOW: u32 = 8 << 20;

/// The most streams that one end lets a link hold.
pub const MAX_STREAMS: usize = 4096;

/// The smallest `DATA` body that a setting can give: 1 KiB.
pub const MIN_FRAME: usize = 1 << 10;

/// The most credit of a stream or of the link. A peer that gives more
/// breaks the protocol (a window is at most [`MAX_WINDOW`]).
pub const MAX_CREDIT: u64 = u32::MAX as u64;

/// The most frames other than `DATA` that wait for the carrier. A peer
/// that sends `PING` or `OPEN` frames and does not read the answers ends
/// the link at this count, so its answers cannot fill the memory.
pub const CONTROL_LIMIT: usize = 8192;

/// The smallest queue of `DATA` bytes that wait for the carrier
/// ([`Settings::queue_limit`]).
pub const MIN_QUEUE: usize = 64 << 10;

/// The longest [`Settings::linger`]: 1 s.
pub const MAX_LINGER: Duration = Duration::from_secs(1);

/// What one end of a link allows and sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// The largest receive window of a stream. A stream starts at
    /// [`INITIAL_WINDOW`], and its window doubles each time its reader
    /// empties the buffer when credit goes back, up to this value. A
    /// stream that stops reading keeps a small window. 16 KiB to 8 MiB.
    pub stream_window: u32,
    /// The receive window of the link: the most bytes of all streams that
    /// this end holds unread. It bounds the memory of a link. It is at
    /// least `stream_window`; a stream that stops reading holds at most
    /// its own window of it, and the other streams use the rest.
    /// 16 KiB to 8 MiB.
    pub link_window: u32,
    /// The most streams of the link at this end, from both ends: an
    /// [`crate::Link::open`] over it fails, and an `OPEN` of the peer over
    /// it gets a reset with [`crate::ResetCode::REFUSED`]. 1 to 4096.
    pub max_streams: usize,
    /// The largest `DATA` body that this end sends. A write is split into
    /// frames of this size or less. 1 KiB to [`MAX_RECORD`].
    pub frame_size: usize,
    /// How long the link is silent before this end sends a `PING`.
    pub keepalive: Duration,
    /// How long the link is silent before this end ends it as dead
    /// ([`crate::Error::Dead`]). Longer than `keepalive`.
    pub dead_after: Duration,
    /// How long the writer holds the `DATA` frames that wait, so that small
    /// writes go to the carrier in one write: at most this time after the
    /// first of them. The batch goes at once when it is full (64 KiB), when
    /// a frame other than `DATA` waits (the end of a stream, for example),
    /// or when a writer waits for credit or room. `WINDOW`, `PING` and
    /// `PONG` go at once. 0 (the default) holds nothing. 0 to
    /// [`MAX_LINGER`].
    pub linger: Duration,
}

impl Default for Settings {
    /// 1 MiB for each stream, 8 MiB for the link, 256 streams, frames of
    /// 16 KiB, a `PING` after 10 s of silence, dead after 30 s, no linger.
    fn default() -> Settings {
        Settings {
            stream_window: 1 << 20,
            link_window: MAX_WINDOW,
            max_streams: 256,
            frame_size: 16 << 10,
            keepalive: Duration::from_secs(10),
            dead_after: Duration::from_secs(30),
            linger: Duration::ZERO,
        }
    }
}

impl Settings {
    /// The most `DATA` bytes that wait for the carrier: 4 frames, and at
    /// least [`MIN_QUEUE`]. A writer waits for room.
    pub fn queue_limit(&self) -> usize {
        (4 * self.frame_size).max(MIN_QUEUE)
    }

    /// Each value against its limits. [`crate::Link::new`] calls it.
    pub fn check(&self) -> Result<(), SettingsError> {
        let window = MIN_WINDOW..=MAX_WINDOW;
        if !window.contains(&self.stream_window) {
            return Err(SettingsError::StreamWindow(self.stream_window));
        }
        if !window.contains(&self.link_window) || self.link_window < self.stream_window {
            return Err(SettingsError::LinkWindow(self.link_window));
        }
        if !(1..=MAX_STREAMS).contains(&self.max_streams) {
            return Err(SettingsError::MaxStreams(self.max_streams));
        }
        if !(MIN_FRAME..=MAX_RECORD).contains(&self.frame_size) {
            return Err(SettingsError::FrameSize(self.frame_size));
        }
        if self.keepalive.is_zero() || self.dead_after <= self.keepalive {
            return Err(SettingsError::Keepalive { keepalive: self.keepalive, dead_after: self.dead_after });
        }
        if self.linger > MAX_LINGER {
            return Err(SettingsError::Linger(self.linger));
        }
        Ok(())
    }
}

/// A setting out of its limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    StreamWindow(u32),
    LinkWindow(u32),
    MaxStreams(usize),
    FrameSize(usize),
    Keepalive { keepalive: Duration, dead_after: Duration },
    Linger(Duration),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::StreamWindow(v) => {
                write!(f, "a stream window of {v} bytes: give {MIN_WINDOW} to {MAX_WINDOW}")
            }
            SettingsError::LinkWindow(v) => {
                write!(
                    f,
                    "a link window of {v} bytes: give {MIN_WINDOW} to {MAX_WINDOW}, and not less than the stream window"
                )
            }
            SettingsError::MaxStreams(v) => write!(f, "a limit of {v} streams: give 1 to {MAX_STREAMS}"),
            SettingsError::FrameSize(v) => write!(f, "a frame size of {v} bytes: give {MIN_FRAME} to {MAX_RECORD}"),
            SettingsError::Keepalive { keepalive, dead_after } => write!(
                f,
                "a keepalive of {keepalive:?} and a dead time of {dead_after:?}: the keepalive is more than 0, and the dead time is longer"
            ),
            SettingsError::Linger(v) => write!(f, "a linger of {v:?}: give 0 to {MAX_LINGER:?}"),
        }
    }
}

impl std::error::Error for SettingsError {}
