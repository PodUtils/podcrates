//! A pause between two tries that the program can end early. A node that waits
//! for its next try does not know that the network of its host is back; the
//! program that runs it can know. So the program runs the node inside
//! [`with_retry_wake`], and the node waits with [`retry_pause`].

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

/// Gives the future of one pause, whose usual time is the argument. The program
/// ends it at that time, or sooner when it knows a reason for a new try. It also
/// limits how often a pause ends early: a server sees each try.
pub type RetryWake = Arc<dyn Fn(Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

tokio::task_local! {
    static WAKE: RetryWake;
}

/// Run `road`, whose pauses between two tries come from `wake`. It holds for the
/// task of `road` alone, not for a task that `road` starts.
pub async fn with_retry_wake<F: Future>(wake: RetryWake, road: F) -> F::Output {
    WAKE.scope(wake, road).await
}

/// Wait `usual` before the next try, or as the program of [`with_retry_wake`]
/// says. Not for a wait that the far party asked for, nor for one that ends at a
/// limit of its own: those keep their time.
pub async fn retry_pause(usual: Duration) {
    match WAKE.try_with(|wake| wake(usual)) {
        Ok(pause) => pause.await,
        Err(_) => tokio::time::sleep(usual).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn a_pause_ends_early_inside_the_scope_alone() {
        let (usual, start) = (Duration::from_secs(31), Instant::now());
        with_retry_wake(Arc::new(|_| Box::pin(std::future::ready(()))), retry_pause(usual)).await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        with_retry_wake(Arc::new(|usual| Box::pin(tokio::time::sleep(usual))), retry_pause(usual)).await;
        assert_eq!(start.elapsed(), usual, "the program hears the usual time");
        retry_pause(usual).await;
        assert_eq!(start.elapsed(), 2 * usual);
    }
}
