//! The far end of the iroh road: each connection to the endpoint, and each
//! session stream on it, served by the resumable layer's far end, with the
//! sessions kept across links by one keeper (PodUtils/podssh@T-153). A new
//! session reaches its target only after its handshake, as on the reverse road;
//! a client whose key is not admitted gets no session at all
//! (PodUtils/podssh@T-163). The admission is asked for each connection and for
//! each session stream on it, and again for each open one when the caller says
//! that its door changed ([`Door`]).

use std::collections::HashMap;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iroh::endpoint::Connection;
use iroh::{Endpoint, PublicKey};
use pod_session::door::Changes;
use pod_session::keep::Keeper;
use pod_session::record::Role;
use pod_session::{Door, SessionId, Settings, far, handover};
use tokio::io::{AsyncRead, AsyncWrite};

/// How often the sessions whose links are lost are checked for their
/// deadline.
const SWEEP_EVERY: Duration = Duration::from_secs(10);
/// What a client hears of a session that its key lost.
const SHUT: &str = "the node lets this client's key in no more";

/// Serve the sessions of each connection to `endpoint` until it closes. A
/// new session's target comes from `open`; the replay buffers of all
/// sessions stay within `budget` bytes. A connection whose key `admit`
/// refuses is closed with [`crate::allow::REFUSED`] before any stream, and so
/// is one whose key it refuses at a later stream. The keeper says nothing of
/// its budget, and no change of the admission ends an open session: a caller
/// that shows those lines, or whose admission changes, gives a keeper with its
/// `pod_session::budget::Tell` and the door of its process to [`serve_kept`].
pub async fn serve<A, O, F, G>(endpoint: Endpoint, settings: Settings, budget: usize, open: O, admit: G)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
    G: Fn(&PublicKey) -> bool + Clone + Send + Sync + 'static,
{
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    serve_kept(endpoint, settings, budget, open, admit, keeper, Door::new()).await
}

/// [`serve`] with `keeper`, which the reverse road's far end may share, so
/// that a session resumes on either road (PodUtils/podssh@T-164), and with
/// `door`, which the nodes of the process share. At each change of it, `admit`
/// is asked for the key of each open connection, and for the key that opened
/// each session of this road. A no closes the connection, ends each such
/// session, also one that waits for a resume or that goes on over another
/// road, and shuts its target. A session that a handover brought has no key
/// here: its end-to-end channel asks for it. `admit` runs on the runtime, so
/// it must be quick. When the future is dropped, the open sessions go on, but
/// their connections take no new stream and hear no change any more.
#[allow(clippy::too_many_arguments)]
pub async fn serve_kept<A, O, F, G>(
    endpoint: Endpoint,
    settings: Settings,
    budget: usize,
    open: O,
    admit: G,
    keeper: Arc<Keeper<A>>,
    door: Arc<Door>,
) where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
    G: Fn(&PublicKey) -> bool + Clone + Send + Sync + 'static,
{
    // A panic of the caller's function is a no, and ends no task of the road.
    let admit = move |key: &PublicKey| catch_unwind(AssertUnwindSafe(|| admit(key))).unwrap_or(false);
    let sweeping = {
        let keeper = Arc::downgrade(&keeper);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SWEEP_EVERY).await;
                let Some(keeper) = keeper.upgrade() else { return };
                keeper.expire().await;
            }
        })
    };
    let opened = Arc::new(Opened::default());
    let shutting = {
        let (keeper, opened, admit) = (Arc::downgrade(&keeper), opened.clone(), admit.clone());
        let mut changes = door.changes();
        tokio::spawn(async move {
            loop {
                changes.next().await;
                let Some(keeper) = keeper.upgrade() else { return };
                for id in opened.refused(&keeper, &admit) {
                    // On its own task: one link that does not stop holds no
                    // other session open.
                    let keeper = keeper.clone();
                    tokio::spawn(async move { keeper.end(&id, SHUT).await });
                }
            }
        })
    };
    each_stream(endpoint, admit.clone(), door, move |key, since, stream| {
        let (keeper, open, admit, opened) = (keeper.clone(), open.clone(), admit.clone(), opened.clone());
        async move {
            let sessions = keeper.clone();
            let open = move || async move {
                // First, so that each change from here on finds it.
                opened.insert(key, &sessions);
                let lost = || since.came() && !admit(&key);
                if lost() {
                    return Err(SHUT.to_string());
                }
                let target = open().await?;
                if lost() { Err(SHUT.to_string()) } else { Ok(target) }
            };
            far::serve(stream, Role::NODE, settings, &keeper, budget, open).await;
        }
    })
    .await;
    sweeping.abort();
    shutting.abort();
}

/// Give each admitted stream, with the key of its client, to a caller that
/// owns the keeper and its sweep. `admit` is asked for each connection, for
/// each stream on it, and for each open connection at a change of `door`; a no
/// closes the connection. The session itself stays: it waits for a resume until
/// its deadline, or goes on over another road, so the caller ends it. Dropping the listener also
/// stops new streams on old connections.
pub async fn serve_links<G, S, F>(endpoint: Endpoint, admit: G, door: Arc<Door>, serve: S)
where
    G: Fn(&PublicKey) -> bool + Clone + Send + Sync + 'static,
    S: Fn(PublicKey, crate::Stream) -> F + Clone + Send + Sync + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    // A panic of the caller's function is a no, and ends no task of the road.
    let admit = move |key: &PublicKey| catch_unwind(AssertUnwindSafe(|| admit(key))).unwrap_or(false);
    each_stream(endpoint, admit, door, move |key, _, stream| serve(key, stream)).await;
}

/// [`serve_links`], and `serve` also gets what the door says from before the
/// question for its stream on.
async fn each_stream<G, S, F>(endpoint: Endpoint, admit: G, door: Arc<Door>, serve: S)
where
    G: Fn(&PublicKey) -> bool + Clone + Send + Sync + 'static,
    S: Fn(PublicKey, Changes, crate::Stream) -> F + Clone + Send + Sync + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    let mut connections = tokio::task::JoinSet::new();
    while let Some(incoming) = endpoint.accept().await {
        while connections.try_join_next().is_some() {}
        let (serve, admit, door) = (serve.clone(), admit.clone(), door.clone());
        connections.spawn(async move {
            // A connection that fails its own handshake carries nothing.
            let Ok(connection) = incoming.await else { return };
            let (key, mut changes) = (connection.remote_id(), door.changes());
            // The handshake proved the client's key; the allowlist decides.
            if !admit(&key) {
                return refuse(&connection);
            }
            loop {
                let accepting = crate::stream::accept_session(&connection);
                tokio::pin!(accepting);
                let stream = loop {
                    tokio::select! {
                        biased;
                        () = changes.next() => if !admit(&key) {
                            return refuse(&connection);
                        },
                        stream = &mut accepting => break stream,
                    }
                };
                let stream = match stream {
                    Ok(stream) => stream,
                    Err(_) if connection.close_reason().is_some() => return,
                    // A stream that the client spoiled: the connection can
                    // hold others, so its watch goes on.
                    Err(_) => continue,
                };
                // From before the question, for the open of the target.
                let since = door.changes();
                if !admit(&key) {
                    return refuse(&connection);
                }
                tokio::spawn(serve(key, since, stream));
            }
        });
    }
}
/// Close the connection of a key that the admission refuses.
fn refuse(connection: &Connection) {
    connection.close(crate::allow::REFUSED.into(), crate::allow::REFUSED_REASON.as_bytes());
}

/// The key that opened each session of this road.
#[derive(Default)]
struct Opened(Mutex<HashMap<SessionId, PublicKey>>);

impl Opened {
    /// The session whose target opens now is one of `key`. The sessions that
    /// `keeper` forgot go.
    fn insert<A>(&self, key: PublicKey, keeper: &Keeper<A>) {
        let Some(id) = handover::current() else { return };
        let mut by_id = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        forget_gone(&mut by_id, keeper);
        by_id.insert(id, key);
    }

    /// The sessions of each key that `admit` refuses now, one question for
    /// each key.
    fn refused<A>(&self, keeper: &Keeper<A>, admit: &impl Fn(&PublicKey) -> bool) -> Vec<SessionId> {
        let by_id = {
            let mut by_id = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            forget_gone(&mut by_id, keeper);
            by_id.clone()
        };
        let mut answers = HashMap::new();
        by_id
            .into_iter()
            .filter(|(_, key)| !*answers.entry(*key).or_insert_with(|| admit(key)))
            .map(|(id, _)| id)
            .collect()
    }
}

fn forget_gone<A>(by_id: &mut HashMap<SessionId, PublicKey>, keeper: &Keeper<A>) {
    let sessions = keeper.sessions.lock().unwrap_or_else(PoisonError::into_inner);
    by_id.retain(|id, _| sessions.contains(id));
}
