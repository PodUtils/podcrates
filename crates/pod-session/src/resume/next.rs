//! What the caller of [`super::run`] gives for a lost link, or for a move.

/// What the caller gives in place of a lost link, or for a move.
pub enum Next<L> {
    /// A new link to the far end, nothing read from it yet.
    Link(L),
    /// The same, over the relay that carries the session now: a move there
    /// goes on with the pace of the old link, as the path is the same.
    SameRelay(L),
    /// No link this time; the driver waits its backoff and asks again.
    Retry(String),
    /// The session must not resume, for this reason (a close that says so).
    Stop(String),
}
