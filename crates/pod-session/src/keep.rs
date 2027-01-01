//! The sessions that a far end keeps across links. A session's
//! target and state wait after its link is lost, until the client resumes it
//! on a new link or the deadline passes; then the target is shut and the
//! session forgotten.
//!
//! A resume can come while the far end still runs the old link, which it has
//! not yet seen fail: the old link is told to stop, and the new one goes on
//! from the client's offset once it has. The newest resume wins: the client
//! runs one handshake at a time, so an older resume that still waits is a
//! link that the client left, and it gives way. Newest is by the order of
//! the handshakes, which [`super::far::accept`] numbers before it answers,
//! not by the order in which their tasks start.
//!
//! A session that ended, whose client can have lost the link before the last
//! `CLOSE` of either side, keeps its id alone until the deadline: its target is
//! shut and its buffer goes, and a resume hears the `CLOSE`, with the failure of
//! the application where there was one. Each slot is charged against the far end's
//! budget by what it can hold ([`super::budget`]). A session whose
//! client asked it to end with its link ([`super::once`], podssh T-612) is
//! forgotten, and its target shut, as its link ends, whatever the end. A new
//! session holds its place from before the dial of its target (`place`).
//! The sessions go to the binary that takes this one's place, and come from
//! the one before, in [`crate::handover`].

mod admit;
mod end;
mod handover;
mod lend;
mod place;
mod resumed;
mod roads;
mod sweep;

pub use admit::{Admitted, UNADMITTED_WAIT, admitted_at_once};
pub use place::Place;
pub use resumed::RESUME;
use resumed::{NotTaken, Taken};
pub use sweep::{SWEEP_EVERY, sweep};

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;
use tokio::time::Instant;

use super::Settings;
use super::budget::{Tell, Told};
use super::decode::Decoder;
use super::far::{Accepted, last_word};
use super::handshake::Established;
use super::link::Link;
use super::pump::{self, Carry, End, Ended, Stall, Watch};
use super::secret::SessionId;
use super::sessions::Sessions;

/// How long a resume waits for the old link of its session to stop.
const STOP_WAIT: Duration = Duration::from_secs(10);
/// How often a resume looks at the session again while it waits: `done` is
/// the signal, and this the fallback for a signal that came before the wait.
const STOP_CHECK: Duration = Duration::from_millis(50);
enum Slot<A> {
    /// The target is dialed now: the place of the session, which its
    /// [`place::Place`] gives back when no session comes of it.
    Opening { admitted: Admitted },
    /// A link carries the session; its `watch` stops it, and `done` tells
    /// when it has ended. `state` is the session's, for the count of its
    /// buffer. `number` is the link's resume, 0 for the first link.
    Live { watch: Arc<Watch>, done: Arc<Notify>, state: Arc<Mutex<Link>>, admitted: Admitted, number: u64 },
    /// No link: the target and the state wait until `until`.
    Idle { app: A, carry: Box<Carry>, until: Instant, admitted: Admitted },
    /// The session ended, and the last `CLOSE` of either side can be lost with the
    /// link: no target and no buffer, only the id, whose secret the handshake of a
    /// resume proves, until `until`. The resume then gets the `CLOSE`, with
    /// `reason`: empty, or why the application failed or nothing carries it on.
    Closed { until: Instant, reason: String },
}

impl<A> Slot<A> {
    /// The bytes of the budget that the slot holds: `each`, a whole
    /// buffer, while the buffer can still fill; once the target ended, the
    /// buffer can only empty, so the bytes kept for either side, at most
    /// `each`; nothing before the client is let in, or for an id alone. A
    /// link stays charged whole: the bytes that it holds are the pump's.
    fn charge(&self, each: usize) -> usize {
        match self {
            Slot::Opening { admitted } => usize::from(admitted.load(Ordering::SeqCst)) * each,
            Slot::Live { admitted, .. } | Slot::Idle { admitted, .. } if !admitted.load(Ordering::SeqCst) => 0,
            Slot::Idle { carry, .. } if carry.app_ended() => {
                lock(&carry.state).kept().saturating_add(carry.undelivered()).min(each)
            }
            Slot::Live { .. } | Slot::Idle { .. } => each,
            Slot::Closed { .. } => 0,
        }
    }

    /// When a slot with no link is forgotten.
    fn until(&self) -> Option<Instant> {
        match self {
            Slot::Idle { until, .. } | Slot::Closed { until, .. } => Some(*until),
            Slot::Opening { .. } | Slot::Live { .. } => None,
        }
    }
}

/// Whether a session that `end` left needs nothing more than its id:
/// this side's `CLOSE` went out after its target's last byte, the
/// client acknowledged each byte, and no byte of the client's waits for the
/// target. A resume could then only carry the `CLOSE` again.
fn closed_but_unanswered(end: &End, carry: &Carry) -> bool {
    matches!(end, End::Closing) && carry.app_ended() && carry.undelivered() == 0 && lock(&carry.state).kept() == 0
}

/// Whether the client may not know how the session ended: its `CLOSE` was answered
/// on a link that can be dead, or this side's application failed for `why`.
fn unheard(end: &End, why: &str) -> bool {
    match end {
        End::Closed(reason) => reason.is_empty(),
        End::LocalEnd => !why.is_empty(),
        _ => false,
    }
}

/// The sessions of a far end, with their targets, across links.
pub struct Keeper<A> {
    /// The secrets and the offsets, for the handshake ([`super::far::accept`]).
    pub sessions: Mutex<Sessions>,
    slots: Mutex<HashMap<SessionId, Slot<A>>>,
    /// The newest resume of each session, by its number.
    newest: Mutex<HashMap<SessionId, u64>>,
    /// The sessions that [`Keeper::end`] ends, with why: no resume takes one,
    /// and its link stops. Taken under the lock of the slots, or alone.
    ending: Mutex<HashMap<SessionId, String>>,
    deadline: Duration,
    /// When the budget's lines were last said.
    told: Mutex<Told>,
    /// Where the budget's lines go.
    tell: Tell,
    roads: roads::Roads,
}

impl<A> Keeper<A>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
    /// A keeper whose sessions wait `deadline` after a loss.
    pub fn new(deadline: Duration) -> Keeper<A> {
        Keeper {
            sessions: Mutex::new(Sessions::new()),
            slots: Mutex::new(HashMap::new()),
            newest: Mutex::new(HashMap::new()),
            ending: Mutex::new(HashMap::new()),
            deadline,
            told: Mutex::new(Told::default()),
            tell: Tell::default(),
            roads: roads::Roads::default(),
        }
    }

    /// This keeper, its budget's lines to `tell`.
    pub fn with_tell(mut self, tell: Tell) -> Keeper<A> {
        self.tell = tell;
        self
    }

    /// Where the budget's lines go, and what changes the budget.
    pub fn tell(&self) -> &Tell {
        &self.tell
    }

    /// The sessions kept with their target, with a link or waiting for one;
    /// not a session that keeps its id alone, which holds nothing, nor one
    /// whose target is dialed now, which only [`Keeper::census`] counts.
    pub fn kept(&self) -> usize {
        lock(&self.slots).values().filter(|slot| matches!(slot, Slot::Live { .. } | Slot::Idle { .. })).count()
    }

    /// The sessions that ended and keep their id alone, for a resume that
    /// lost their `CLOSE`.
    pub fn closed(&self) -> usize {
        lock(&self.slots).values().filter(|slot| matches!(slot, Slot::Closed { .. })).count()
    }

    /// When the budget's lines were last said, to say them seldom.
    pub fn told(&self) -> std::sync::MutexGuard<'_, Told> {
        lock(&self.told)
    }

    /// The bytes that the replay buffers of all sessions hold.
    pub fn replay_bytes(&self) -> usize {
        lock(&self.slots)
            .values()
            .map(|slot| match slot {
                Slot::Idle { carry, .. } => lock(&carry.state).kept(),
                Slot::Live { state, .. } => lock(state).kept(),
                Slot::Opening { .. } | Slot::Closed { .. } => 0,
            })
            .sum()
    }

    /// Carry a new session's first link, with `app`, its target.
    pub async fn run_new<L>(&self, accepted: Accepted<L>, app: A) -> Ended
    where
        L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        self.run_new_admitted(accepted, app, admitted_at_once()).await
    }

    /// [`Keeper::run_new`] for a session whose client is let in above the
    /// layer later, when `admitted` is set.
    pub async fn run_new_admitted<L>(&self, accepted: Accepted<L>, app: A, admitted: Admitted) -> Ended
    where
        L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let budget = accepted.budget();
        let (link, decoder, established, settings) = accepted.into_parts();
        let carry = Carry::new(settings.link(&established));
        lock(&self.sessions).attach(&established.id, carry.state.clone());
        let (watch, done) = (Arc::new(self.watch(&established.id, &settings)), Arc::new(Notify::new()));
        let live = Slot::Live {
            watch: watch.clone(),
            done: done.clone(),
            state: carry.state.clone(),
            admitted: admitted.clone(),
            number: 0,
        };
        lock(&self.slots).insert(established.id, live);
        self.lend(settings.replay_capacity, budget);
        self.carry(established.id, app, link, decoder, carry, &watch, &done, admitted).await
    }

    /// Carry a resumed session onto `accepted`'s link: its old link stops
    /// first, then the bytes go on from the client's received offset. An
    /// error when the session is no longer kept, or the client asks for
    /// bytes that this side no longer has; the session then ends.
    pub async fn run_resumed<L>(&self, accepted: Accepted<L>) -> Result<Ended, String>
    where
        L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (number, by, budget) = (accepted.resume(), accepted.link_name().to_string(), accepted.budget());
        let (mut link, decoder, established, settings) = accepted.into_parts();
        let id = established.id;
        // Only raised: an older resume whose task starts late gives way.
        {
            let mut newest = lock(&self.newest);
            let at = newest.entry(id).or_insert(number);
            *at = (*at).max(number);
        }
        let (watch, done) = (Arc::new(self.watch(&id, &settings)), Arc::new(Notify::new()));
        let (app, mut carry, admitted, stopped) = match self.take(&established, number, &watch, &done).await {
            Ok(taken) => taken,
            Err(not) => {
                resumed::not_taken(&self.tell, &id, (number, &by), &resumed::why_not(&not));
                // The client hears the session's end, not a lost link.
                if let Some(word) = resumed::word(&not) {
                    last_word(&mut link, &word).await;
                }
                return Err(not.to_string());
            }
        };
        if established.peer_received == crate::byte_limit::OFFSET {
            lock(&self.slots).remove(&id);
            self.forget(&id);
            done.notify_waiters();
            drop(app);
            return Ok(crate::byte_limit::answer(link, decoder, carry, &self.tell).await);
        }
        let mut again = Vec::new();
        let sent_again = resumed::send_again(&established, &carry.state, &mut again);
        let again_bytes = match sent_again {
            Ok(n) => n,
            // One that was late on its way, or one that ends the session.
            Err(not_kept) => {
                resumed::not_taken(&self.tell, &id, (number, &by), &not_kept.to_string());
                self.waits_or_ends(id, app, carry, admitted, not_kept.late()).await;
                done.notify_waiters();
                last_word(&mut link, &not_kept.refusal()).await;
                return Err(not_kept.to_string());
            }
        };
        // The far end's line of the resume: where each end was, and what
        // held the session (PodUtils/podssh#283).
        let (client, accepted, received) =
            (established.peer_received, established.received, lock(&carry.state).received());
        let held = carry.undelivered();
        let room = (lock(&carry.state).room(), settings.window);
        let taken = Taken { number, by, client, accepted, received, held, again: again_bytes, stopped, room };
        resumed::took(&self.tell, &id, &taken);
        // The window of this link's road, which can be larger than the last
        // one's.
        lock(&carry.state).want(settings.wanted());
        self.lend(settings.replay_capacity, budget);
        // The pump sends the bytes that the client lacks while it reads the
        // client's.
        carry.send_again(again);
        Ok(self.carry(id, app, link, decoder, carry, &watch, &done, admitted).await)
    }

    /// The target and the state of a kept session for resume `number`, the
    /// link that held it stopped, with the number of that link's resume (0
    /// for the first link). The new link's `watch` and `done` take the
    /// slot in the same lock that empties it, so a resume that looks next
    /// finds this link, and stops it.
    async fn take(
        &self,
        established: &Established,
        number: u64,
        watch: &Arc<Watch>,
        done: &Arc<Notify>,
    ) -> Result<(A, Carry, Admitted, Option<u64>), NotTaken> {
        let (id, deadline) = (&established.id, Instant::now() + STOP_WAIT);
        let mut stopped = None;
        loop {
            let stopping = {
                let mut slots = lock(&self.slots);
                // A late resume does not stop the link that went on.
                if let Some(Slot::Live { state, .. }) = slots.get(id) {
                    resumed::fits(established, state).map_err(NotTaken::Late)?;
                }
                // Read under the lock of the slots: a newer resume raised it
                // before it took the slot, so an older one stops no newer link.
                match lock(&self.newest).get(id) {
                    Some(newest) if *newest == number => {}
                    Some(newest) => return Err(NotTaken::Newer(*newest)),
                    None => return Err(NotTaken::Ended(String::new())),
                }
                if let Some(reason) = lock(&self.ending).get(id) {
                    return Err(NotTaken::Ended(reason.clone()));
                }
                match slots.remove(id) {
                    Some(Slot::Idle { app, carry, admitted, .. }) => {
                        let (watch, done, state) = (watch.clone(), done.clone(), carry.state.clone());
                        slots.insert(*id, Slot::Live { watch, done, state, admitted: admitted.clone(), number });
                        return Ok((app, *carry, admitted, stopped));
                    }
                    Some(Slot::Live { watch, done, state, admitted, number: older }) => {
                        watch.stop.notify_one();
                        stopped = Some(older);
                        slots.insert(*id, Slot::Live { watch, done: done.clone(), state, admitted, number: older });
                        Some(done)
                    }
                    // The id stays until its deadline, for each resume
                    // that lost the `CLOSE`.
                    Some(Slot::Closed { until, reason }) => {
                        slots.insert(*id, Slot::Closed { until, reason: reason.clone() });
                        return Err(NotTaken::Ended(reason));
                    }
                    Some(opening @ Slot::Opening { .. }) => {
                        slots.insert(*id, opening);
                        None
                    }
                    None => None,
                }
            };
            // No link and no state, while the handshake still knows the
            // session: its first link's task has not put them in yet, as
            // while a node opens its target, which a client whose first link
            // fell then resumes. It ended only once the handshake forgot it.
            if stopping.is_none() && !lock(&self.sessions).contains(id) {
                lock(&self.newest).remove(id);
                return Err(NotTaken::Ended(String::new()));
            }
            if Instant::now() >= deadline {
                return Err(NotTaken::Stuck);
            }
            match stopping {
                Some(stopping) => {
                    // Asked for before the look, so an end between the two wakes it.
                    let ended = stopping.notified();
                    tokio::pin!(ended);
                    ended.as_mut().enable();
                    let holds =
                        |slot: &Slot<A>| matches!(slot, Slot::Live { done, .. } if Arc::ptr_eq(done, &stopping));
                    if lock(&self.slots).get(id).is_some_and(holds) {
                        let _ = tokio::time::timeout(STOP_CHECK, ended).await;
                    }
                }
                None => tokio::time::sleep(STOP_CHECK).await,
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn carry<L>(
        &self,
        id: SessionId,
        mut app: A,
        link: L,
        decoder: Decoder,
        mut carry: Carry,
        watch: &Watch,
        done: &Arc<Notify>,
        admitted: Admitted,
    ) -> Ended
    where
        L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let _place = place::Place::carried(self, id, done.clone());
        // An end that came while the target opened saw no link to stop.
        if lock(&self.ending).contains_key(&id) {
            watch.stop.notify_one();
        }
        let ended = pump::run(&mut app, link, decoder, &mut carry, watch).await;
        // Its client asked for no resume: nothing waits for one.
        let once = lock(&carry.state).once();
        let kept = ended.end.resumable() && !once;
        let ending = lock(&self.ending).get(&id).cloned();
        let why = lock(&carry.state).close_reason();
        if kept && (ending.is_some() || closed_but_unanswered(&ended.end, &carry)) || !once && unheard(&ended.end, &why)
        {
            self.keep_id_alone(id, app, admitted, ending.unwrap_or(why)).await;
        } else if kept {
            self.idle(id, app, carry, admitted);
        } else {
            lock(&self.slots).remove(&id);
            self.forget(&id);
            // The target learns that the session is over.
            let _ = app.shutdown().await;
        }
        // Each resume that waits looks at the session again.
        done.notify_waiters();
        ended
    }

    /// The watch of a link of session `id`, whose waits that hold go to
    /// the keeper's sink.
    fn watch(&self, id: &SessionId, settings: &Settings) -> Watch {
        let stall = Stall { tell: self.tell.clone(), session: id.short() };
        Watch::far_end().settled(settings).stalling(stall)
    }

    /// No client can resume the session from now on.
    fn forget(&self, id: &SessionId) {
        lock(&self.sessions).remove(id);
        lock(&self.newest).remove(id);
        lock(&self.ending).remove(id);
    }

    /// How long a session with no link waits for a resume: the deadline, or
    /// less while its client was not let in.
    fn wait(&self, admitted: &Admitted) -> Duration {
        if admitted.load(Ordering::SeqCst) { self.deadline } else { self.deadline.min(UNADMITTED_WAIT) }
    }

    /// The session waits for a resume.
    fn idle(&self, id: SessionId, app: A, carry: Carry, admitted: Admitted) {
        let until = Instant::now() + self.wait(&admitted);
        lock(&self.slots).insert(id, Slot::Idle { app, carry: Box::new(carry), until, admitted });
    }

    /// The session ended, and only its id waits, as long as a lost session
    /// would: the target is shut, the buffer and the state go, and
    /// the secret and the offset stay for the handshake of a resume, which
    /// then hears the `CLOSE` with `reason`. The slot comes first, so that a resume that
    /// waits for this link finds it.
    async fn keep_id_alone(&self, id: SessionId, mut app: A, admitted: Admitted, reason: String) {
        lock(&self.sessions).detach(&id);
        self.room_for_an_id();
        let until = Instant::now() + self.wait(&admitted);
        lock(&self.slots).insert(id, Slot::Closed { until, reason });
        let _ = app.shutdown().await;
    }

    /// Forget each session whose link has been lost for longer than the
    /// deadline, and each id kept alone as long: a target is shut, and no
    /// client can resume it. The count forgotten.
    pub async fn expire(&self) -> usize {
        self.expire_at(Instant::now()).await
    }

    /// [`Keeper::expire`] as at `now`. A test gives a later `now`: a far end
    /// whose clock ran on while its client's stood still, as on a client's
    /// host that slept.
    pub async fn expire_at(&self, now: Instant) -> usize {
        let expired: Vec<(SessionId, Option<A>)> = {
            let mut slots = lock(&self.slots);
            let ids: Vec<SessionId> = slots
                .iter()
                .filter(|(_, slot)| slot.until().is_some_and(|until| until <= now))
                .map(|(id, _)| *id)
                .collect();
            ids.into_iter()
                .filter_map(|id| match slots.remove(&id) {
                    Some(Slot::Idle { app, .. }) => Some((id, Some(app))),
                    Some(Slot::Closed { .. }) => Some((id, None)),
                    _ => None,
                })
                .collect()
        };
        let count = expired.len();
        for (id, app) in expired {
            self.forget(&id);
            if let Some(mut app) = app {
                let _ = app.shutdown().await;
            }
        }
        count
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
