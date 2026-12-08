//! The admission of a session's client by what runs above the layer.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How long a session whose client was not let in yet waits for a resume:
/// the channel's handshake has as long for each step, and a session kept
/// longer would only hold a visitor's handshake.
pub const UNADMITTED_WAIT: Duration = Duration::from_secs(30);

/// Whether what runs above the layer let a session's client in: the
/// end-to-end channel's admission of its key. A session counts
/// against the budget once it is admitted, and waits the whole deadline for
/// a resume only then: a visitor with no key, which can reach the layer of a
/// public name, takes nothing from the clients with one.
pub type Admitted = Arc<AtomicBool>;

/// An admission that holds from the start: a road that checks its client
/// before the layer, or has nothing above it that checks.
pub fn admitted_at_once() -> Admitted {
    Arc::new(AtomicBool::new(true))
}
