use std::sync::atomic::fence;

use super::*;

/// A mark of the reactor that it found no room on the way to an app. The app
/// makes room, takes the mark, and kicks the reactor for it.
///
/// Each side writes one thing and then reads the other: the reactor sets the
/// mark and looks for room again, the app makes room and looks for the mark. An
/// acquire and a release do not order a write before a later read, on x86
/// neither: both sides could then read the old value, and nobody would move the
/// bytes before the next tick. A fence of each side lets one of them see the
/// other.
#[derive(Debug, Default)]
pub(super) struct Mark(AtomicBool);

impl Mark {
    /// Set the mark, then `look` for room again.
    pub(super) fn set_and<R>(&self, look: impl FnOnce() -> R) -> R {
        self.0.store(true, Ordering::Relaxed);
        fence(Ordering::SeqCst);
        look()
    }

    /// After the app made room: true one time after a mark.
    pub(super) fn take(&self) -> bool {
        fence(Ordering::SeqCst);
        self.0.load(Ordering::Relaxed) && self.0.swap(false, Ordering::AcqRel)
    }
}
