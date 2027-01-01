//! The sessions that outlive their WebSocket (`--resume`): the resumable layer of
//! `pod-session` between a WebSocket and a target.
//!
//! The client asks with [`ASKED`] in the query of the upgrade, and the server
//! answers with [`HEADER`] in its 101. A client that does not ask, or a server
//! with no `--resume`, has a plain connection. The token, the `Origin` and the
//! name of the target are checked for each WebSocket, and a resume proves the
//! secret of its session beside them.
//!
//! The target and its slot are one value ([`Host`]), which the keeper of the
//! sessions holds while no WebSocket carries the session. Its drop gives the
//! slot back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use pod_core::http1::Request;
use pod_core::stop::Socket;
use pod_session::keep::{Keeper, sweep};
use pod_session::replay::DEFAULT_CAPACITY as WINDOW;
use pod_session::ws_link::Link;
use pod_session::{End, OsEntropy, Role, SessionId, far};
use pod_ws::RelaySession;
use pod_ws::close::code;
use tokio::net::TcpStream;
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio::time::{sleep, timeout};

use crate::ahead::OVER;
use crate::carry::STOPS;
use crate::conn;
use crate::host::{Host, Shared};
use crate::note::Note;
use crate::portal::{Portal, Settings};

/// What a client asks in the query of its upgrade.
const ASKED: [(&str, Asked); 2] = [("session=new", Asked::New), ("session=resume", Asked::Resume)];

/// The header of the 101 of a server that keeps the session.
pub(crate) const HEADER: (&str, &str) = ("X-Podportal-Session", "pod-session.v1");

/// The most bytes of a client that a session holds for its target: the window of
/// `pod-dial`, and some more. A client with a larger one is not read past it.
pub(crate) const HOLD: usize = WINDOW + (1 << 20);

/// The most resumes whose session is not proven yet.
pub(crate) const RESUMES: usize = 64;

/// Why a session ends that was away the longest when as many as the limit of
/// the connections were.
const AWAY_FULL: &str = "away_full";

/// What the client asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// A plain connection.
    Plain,
    New,
    Resume,
}

/// What `head` asks for.
pub(crate) fn asked(head: &Request) -> Asked {
    let query = head.target.split_once('?').map_or("", |(_, query)| query);
    let asked = |part: &str| ASKED.iter().find(|(word, _)| *word == part).map(|(_, asked)| *asked);
    query.split('&').find_map(asked).unwrap_or(Asked::Plain)
}

/// The sessions of a server that outlive their WebSocket.
pub(crate) struct Layer {
    keeper: Arc<Keeper<Host>>,
    sweeps: AtomicBool,
    settings: pod_session::Settings,
    /// Each session whose target lives.
    known: Mutex<HashMap<SessionId, Weak<Shared>>>,
    resumes: Semaphore,
}

impl Layer {
    /// None where no session outlives its WebSocket.
    pub(crate) fn of(settings: &Settings) -> Option<Layer> {
        let time = settings.resume;
        // No relay with a bound of its own is between the two ends.
        let own = pod_session::Settings { resume_deadline: time, hold: HOLD, ..pod_session::Settings::default() };
        (!time.is_zero()).then(|| Layer {
            keeper: Arc::new(Keeper::new(time)),
            sweeps: AtomicBool::new(false),
            settings: own.off_the_pair(),
            known: Mutex::default(),
            resumes: Semaphore::new(RESUMES),
        })
    }

    fn known(&self) -> MutexGuard<'_, HashMap<SessionId, Weak<Shared>>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// End the sessions whose client is away the longest, until `most` wait. One
    /// that waits ahead has no target: it does not count, and ends no other one.
    fn bound(&self, most: usize) {
        let ended: Vec<Host> = {
            let known = self.known();
            let away = known.iter().filter_map(|(id, shared)| {
                let shared = shared.upgrade().filter(|shared| shared.admitted.load(Ordering::SeqCst))?;
                Some((shared.away()?, *id, shared))
            });
            let mut away: Vec<_> = away.collect();
            away.sort_by_key(|(since, ..)| *since);
            // One that another task ends now counts here until its target is
            // gone, and is the first: two tasks at once end no session too few.
            let over = away.len().saturating_sub(most);
            let ends = away.into_iter().take(over).filter_map(|(_, id, shared)| {
                let host = self.keeper.end_waiting(&id, AWAY_FULL)?;
                shared.ends(AWAY_FULL);
                Some(host)
            });
            ends.collect()
        };
        // Outside the lock: each one has a line of the log.
        drop(ended);
    }

    /// A place for a resume that is not proven yet.
    pub(crate) fn resume(&self) -> Option<SemaphorePermit<'_>> {
        self.resumes.try_acquire().ok()
    }
}

/// Carry a session over `session`, whose client got its 101, until this
/// WebSocket or the session ends. `host` is the target of a new session; none
/// for a resume, which brings no target.
pub(crate) async fn carry(
    portal: &Arc<Portal>,
    layer: &Layer,
    session: RelaySession<TcpStream>,
    host: Option<Host>,
    proving: Option<SemaphorePermit<'_>>,
    socket: &mut Socket,
) {
    sweep(&layer.keeper, &layer.sweeps);
    let session = Arc::new(session);
    let link = Link::start_shared(session.clone(), Vec::new(), "the client");
    let unknown = |_: &SessionId| Err("a resume names its session".to_string());
    let room: Option<far::Room<'_>> = if host.is_none() { Some(&unknown) } else { None };
    let (keeper, times) = (&layer.keeper, portal.times());
    let mut entropy = OsEntropy;
    let greeted = far::accept_with_room(link, Role::NODE, layer.settings, &keeper.sessions, &mut entropy, room);
    let accepted = tokio::select! {
        accepted = greeted => accepted,
        // A hand-over lets the client open what it was promised.
        () = conn::hurried(portal, socket) => return,
    };
    let Ok(accepted) = accepted else { return };
    drop(proving);
    let id = accepted.established().id;
    let resumed = accepted.established().resumed;
    let shared = match &host {
        Some(host) if !resumed => {
            let mut known = layer.known();
            known.retain(|_, shared| shared.strong_count() > 0);
            known.insert(id, Arc::downgrade(&host.shared));
            host.shared.clone()
        }
        // Its target ended a moment ago: the keeper says so to the client.
        _ => match layer.known().get(&id).and_then(Weak::upgrade) {
            Some(shared) => shared,
            None => Shared::new(portal, 0),
        },
    };
    let (link_number, away) = shared.links(&session);
    if let Some(away) = away {
        portal.note(shared.line(portal, Note::info("portal.back")).with("away_seconds", away.as_secs()));
    }
    let run = async {
        match host {
            Some(host) if !resumed => {
                let admitted = host.shared.admitted.clone();
                Some(keeper.run_new_admitted(accepted, host, admitted).await)
            }
            _ => keeper.run_resumed(accepted).await.ok(),
        }
    };
    let ends = async {
        let why = tokio::select! {
            biased;
            () = shared.begun() => {
                socket.stopped().await;
                sleep(times.drain).await;
                STOPS
            }
            () = socket.stopped() => STOPS,
            () = sleep(portal.settings.ahead_life) => OVER,
        };
        shared.ends(if why == STOPS { "stopped" } else { OVER });
        // The Close says it to the client, which then does not come back.
        let _ = timeout(times.close, session.send_close(code::GOING_AWAY, why)).await;
        keeper.end(&id, why).await;
        std::future::pending::<()>().await;
    };
    let ended = tokio::select! {
        ended = run => ended,
        () = ends => None,
    };
    // A newer WebSocket can carry the session already.
    let replaced = ended.as_ref().is_none_or(|ended| matches!(ended.end, End::Stopped | End::Retired));
    if shared.left(link_number) {
        if !replaced {
            let why = ended.map(|ended| ended.end.loss()).unwrap_or_default();
            portal.note(shared.line(portal, Note::info("portal.away")).with("text", why));
        }
        // Also after a resume that took nothing: its session waits again.
        layer.bound(portal.settings.max_connections);
    }
    // The last bytes and the Close go out in the tasks of the link.
    let _ = timeout(times.close, async {
        while Arc::strong_count(&session) > 1 {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_says_what_the_client_asks_for() {
        for (target, want) in [
            ("/ws", Asked::Plain),
            ("/ws?dial=lazy", Asked::Plain),
            ("/ws/vm?dial=lazy&session=new", Asked::New),
            ("/ws?session=resume", Asked::Resume),
            ("/ws?session=other&xsession=new", Asked::Plain),
            ("/session=new", Asked::Plain),
        ] {
            let head = Request { method: "GET".into(), target: target.into(), minor: 1, headers: Vec::new() };
            assert_eq!(asked(&head), want, "{target}");
        }
    }
}
