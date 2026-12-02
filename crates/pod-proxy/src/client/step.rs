//! The step of a request that runs when its time limit ends: the dial, or
//! the TLS handshake after it. The time limit of the request and the bound
//! of the handshake are the same, and the limit of the request starts
//! first, so it ends first: the failure takes the stage of the step that
//! ran, not the stage of the request.

use std::cell::Cell;
use std::net::SocketAddr;
use std::sync::Arc;

use pod_core::{BoxFuture, Connected, Datagrams, Dial, Failure, Stage, Target};
use tokio::time::Instant;

tokio::task_local! {
    /// The stage of the step that runs in the request of this task.
    static STEP: Cell<Stage>;
}

/// `work` with a record of its step: [`now`] reads it while `work` runs.
pub(super) async fn tracked<F: Future>(work: F) -> F::Output {
    STEP.scope(Cell::new(Stage::Connect), work).await
}

/// The step that runs, in the scope of [`tracked`]; [`Stage::Connect`]
/// outside it.
pub(super) fn now() -> Stage {
    STEP.try_with(Cell::get).unwrap_or(Stage::Connect)
}

/// Record `stage` as the step that runs, in the scope of [`tracked`].
pub(super) fn set(stage: Stage) {
    let _ = STEP.try_with(|step| step.set(stage));
}

/// A dial that records the step: [`Stage::Connect`] while it dials, and
/// [`Stage::Tls`] after it connected, for the handshake that comes next.
pub(super) struct Marked<'a>(pub(super) &'a dyn Dial);

impl Marked<'_> {
    async fn marked(&self, dialed: impl Future<Output = Result<Connected, Failure>>) -> Result<Connected, Failure> {
        set(Stage::Connect);
        let connected = dialed.await?;
        set(Stage::Tls);
        Ok(connected)
    }
}

impl Dial for Marked<'_> {
    fn label(&self) -> String {
        self.0.label()
    }

    fn proxy_label(&self, target: &Target) -> Option<String> {
        self.0.proxy_label(target)
    }

    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.marked(self.0.dial(target, deadline)))
    }

    fn dial_http<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.marked(self.0.dial_http(target, deadline)))
    }

    fn dial_addrs<'a>(
        &'a self,
        host: &'a str,
        addrs: &'a [SocketAddr],
        deadline: Instant,
    ) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.marked(self.0.dial_addrs(host, addrs, deadline)))
    }

    fn names_inside(&self) -> bool {
        self.0.names_inside()
    }

    fn datagrams<'a>(&'a self) -> BoxFuture<'a, Result<Arc<dyn Datagrams>, Failure>> {
        self.0.datagrams()
    }
}
