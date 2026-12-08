//! The one task that forgets the sessions of a [`Keeper`] whose deadline
//! passed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};

use super::Keeper;

/// How often [`sweep`] forgets the sessions whose deadline passed.
pub const SWEEP_EVERY: Duration = Duration::from_secs(10);

/// One task that forgets the sessions of `keeper` whose deadline passed,
/// each [`SWEEP_EVERY`], and shuts their targets, until the keeper goes;
/// none where `started` says that one runs. The caller starts it inside its
/// runtime, with its first link.
pub fn sweep<A>(keeper: &Arc<Keeper<A>>, started: &AtomicBool)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    if started.swap(true, Ordering::SeqCst) {
        return;
    }
    let keeper = Arc::downgrade(keeper);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(SWEEP_EVERY).await;
            let Some(keeper) = keeper.upgrade() else { return };
            keeper.expire().await;
        }
    });
}
