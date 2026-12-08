//! The feed of the node keys on tokio: one ask each [`super::feed::EVERY`]
//! (or later, by a `Retry-After`), the bearer read again for each, the copy
//! written whole or touched, and each line to the caller's events. The
//! caller gives the fetch: its client, its way out and its trust; this
//! crate reads no environment variable. The fetch asks the URL with GET and
//! the headers it gets, follows no redirect, reads [`super::feed::MOST`]
//! bytes at most, and ends within [`super::feed::ASK_WAIT`]; its failure
//! names no path and no bearer.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use pod_core::Events;
use tokio::task::JoinHandle;

use super::feed::{Answer, Feed, Step, Store, read_bearer};
use super::keys::{copy_age, touch, write_whole};

/// The caller's fetch of the URL with these headers.
pub type Fetch = Arc<
    dyn Fn(Vec<(&'static str, String)>) -> Pin<Box<dyn Future<Output = Result<Answer, String>> + Send>> + Send + Sync,
>;

/// A feed and where it keeps its copy and finds its bearer.
#[derive(Clone)]
pub struct FeedTask {
    /// Shared with `/health` ([`Feed::health`]).
    pub feed: Arc<Mutex<Feed>>,
    /// The copy, which the server's [`super::Admission::Fetched`] reads.
    pub file: PathBuf,
    /// The file of the bearer.
    pub token: PathBuf,
    pub fetch: Fetch,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl FeedTask {
    /// One ask, and what its answer did.
    pub async fn once(&self) -> Step {
        let age = copy_age(&self.file, SystemTime::now());
        let got = match read_bearer(&self.token) {
            Ok(bearer) => {
                let headers = lock(&self.feed).ask(self.file.is_file()).headers(&bearer);
                (self.fetch)(headers).await
            }
            Err(why) => Err(format!("the bearer: {why}")),
        };
        lock(&self.feed).answer(got, age, &mut |store| keep(&self.file, store))
    }

    /// Ask now, and again after each wait, until the handle is aborted.
    pub fn spawn(self, events: Arc<dyn Events>) -> JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                let step = self.once().await;
                if let Some(said) = step.say {
                    events.event(said);
                }
                tokio::time::sleep(step.wait).await;
            }
        })
    }
}

/// Do to the copy at `file` what an answer asks.
fn keep(file: &Path, store: Store<'_>) -> Result<(), String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    match store {
        Store::Write(bytes) => write_whole(file, bytes, NEXT.fetch_add(1, Ordering::Relaxed)),
        Store::Touch => touch(file),
    }
}
