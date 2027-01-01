//! The doors of a node on one keeper.

use std::future::poll_fn;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;

use pod_core::backoff::backoff;
use pod_core::{BoxFuture, Event, Events};
use pod_session::keep::{Keeper, sweep};
use pod_session::pipe::Pipe;
use pod_session::{Role, Settings, far};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Notify, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout};

use crate::health::{LIVED, lock, rest};
use crate::{Cause, Facts, Miss, State};

/// How long a door may take to register.
const LISTEN: Duration = Duration::from_secs(24);
/// How long the other doors stand after a stop of the pair: the client of a
/// session that ended resumes over one of them, and hears the end.
const LAST_WORDS: Duration = Duration::from_secs(3);
/// What each session hears at a stop of the pair.
const STOPPED: &str = "the owner stopped the pair of the node";

/// Lets the client of a new session in, and says whether the node has room
/// for it. The opener calls it once it knows the client's key, or at once
/// when it checks none; a session that is not let in counts for nothing and
/// waits 30 s for a resume.
pub type Admit = Box<dyn FnOnce() -> bool + Send>;

/// Opens the application of a new session.
pub type Open = Arc<dyn Fn(Admit) -> BoxFuture<'static, Result<Pipe, String>> + Send + Sync>;

/// Each door receives the same application, keeper and admission settings.
pub struct Shared {
    pub keeper: Arc<Keeper<Pipe>>,
    pub open: Open,
    pub settings: Settings,
    pub budget: usize,
}

impl Shared {
    /// Serve one link that a client opened at a door, until it ends. `by`
    /// names the link in the line of a resume. `of_road` is
    /// [`Shared::settings`] with the window and the number of the door's
    /// road. The features and the heartbeat stay those of all doors: a
    /// session agrees on them on its first link and keeps them on each other
    /// road.
    pub async fn serve<L>(&self, link: L, by: String, of_road: Settings)
    where
        L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let Settings { features, heartbeat, replay_capacity, resume_deadline, .. } = self.settings;
        let settings = Settings { features, heartbeat, replay_capacity, resume_deadline, ..of_road };
        let admitted = Arc::new(AtomicBool::new(false));
        let admit: Admit = {
            let (keeper, admitted, budget) = (self.keeper.clone(), admitted.clone(), self.budget);
            Box::new(move || keeper.admit(&admitted, replay_capacity, budget))
        };
        let open = || (self.open)(admit);
        far::serve_admitted_by(link, by, Role::NODE, settings, &self.keeper, self.budget, open, admitted).await;
    }
}

/// A registered door serves until its future ends, with why. Dropping that
/// future must stop the listener. Dropping an unfinished listen cancels
/// registration.
pub type Serving<'a> = BoxFuture<'a, Miss>;

pub trait Door: Send + Sync {
    fn facts(&self) -> &Facts;
    /// Return the service future only after registration succeeds: the door
    /// is then up, and down when the future ends. A service that connects
    /// again by itself tells each loss and each return to `seen`. With
    /// [`Miss::Over`], as for a pair that ended, the door rests from 1 to 15
    /// minutes before each new try ([`Stand::renew`] ends the rest). With the
    /// cause [`Cause::Stopped`] it closes each door ([`Stand::stopped`]).
    fn listen(&self, shared: Arc<Shared>, seen: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>>;
}

/// What a door did so far.
#[derive(Clone, Debug)]
pub struct DoorHealth {
    pub facts: Facts,
    pub state: State,
    pub since: Instant,
    /// Why the door is down. [`Miss::Over`]: it needs a new pair or key.
    pub failure: Option<Miss>,
    /// When the door is tried again, while it waits.
    pub next_try: Option<Instant>,
    /// Why the pair or the ticket of the door is not renewed. The door can
    /// still be up: it ends with its pair. `None` after a renewal.
    pub renewal: Option<String>,
}

struct Census {
    doors: Mutex<Vec<DoorHealth>>,
    /// Ends the wait of each door.
    renewed: Vec<Notify>,
    providers: watch::Sender<Option<usize>>,
    /// The owner stopped the pair of a door: no new session opens.
    ending: Arc<AtomicBool>,
    /// Each door closes for it.
    stopped: watch::Sender<bool>,
    /// The doors that closed.
    closed: watch::Sender<usize>,
    events: Arc<dyn Events>,
}

impl Census {
    /// The owner stopped the pair of a door, so the node ends everywhere: its
    /// sessions hear it while the other doors stand, then those close too.
    async fn end(&self, keeper: &Arc<Keeper<Pipe>>) {
        self.ending.store(true, Ordering::SeqCst);
        let mut ends = JoinSet::new();
        for id in lock(&keeper.sessions).ids() {
            let keeper = keeper.clone();
            ends.spawn(async move { keeper.end(&id, STOPPED).await });
        }
        if !ends.is_empty() {
            sleep(LAST_WORDS).await;
        }
        self.stopped.send_replace(true);
    }
}

/// `open`, until the owner stops the pair of a door.
fn open_until(ending: &Arc<AtomicBool>, open: Open) -> Open {
    let ending = ending.clone();
    Arc::new(move |admit| match ending.load(Ordering::SeqCst) {
        true => Box::pin(async { Err(STOPPED.to_string()) }),
        false => open(admit),
    })
}

/// Where a door tells that it is up or down.
#[derive(Clone)]
pub struct Seen {
    census: Arc<Census>,
    at: usize,
}

impl Seen {
    /// Clients reach the door.
    pub fn up(&self) {
        self.tell(State::Up, None, None);
    }
    /// No client reaches the door, for this cause and reason.
    pub fn down(&self, cause: Cause, why: impl Into<String>) {
        self.tell(State::Down, Some(Miss::Again(cause, why.into())), None);
    }

    /// The door renewed what it stands on, or could not, for this reason: a
    /// mark in the health, and an event when it changes.
    pub fn renewal(&self, result: Result<(), String>) {
        let mut doors = lock(&self.census.doors);
        let door = &mut doors[self.at];
        let before = std::mem::replace(&mut door.renewal, result.err());
        let words = format!("Door {}. Provider {}.", door.facts.id, door.facts.provider);
        let event = match (before, &door.renewal) {
            (None, Some(why)) => Event::warn("way.unrenewed", format!("{words} Reason: {why}")),
            (Some(_), None) => Event::info("way.renewed", words),
            _ => return,
        };
        drop(doors);
        self.census.events.event(event);
    }

    /// The door closed, as the owner stopped the pair of this one or of another.
    fn closed(&self) {
        let known = lock(&self.census.doors)[self.at].failure.as_ref().map(Miss::cause);
        if known != Some(Cause::Stopped) {
            let why = "The owner stopped the pair of another door, so the node closed each one.";
            self.tell(State::Down, Some(Miss::Over(Cause::Stopped, why.into())), None);
        }
    }

    fn tell(&self, state: State, failure: Option<Miss>, next_try: Option<Instant>) {
        let mut doors = lock(&self.census.doors);
        let door = &mut doors[self.at];
        let changed = door.state != state;
        (door.failure, door.next_try) = (failure, next_try);
        if !changed {
            return;
        }
        (door.state, door.since) = (state, Instant::now());
        let words = format!("Door {}. Provider {}.", door.facts.id, door.facts.provider);
        let event = match &door.failure {
            Some(why) => Event::warn("way.down", format!("{words} Reason: {why}")),
            None => Event::info("way.up", words),
        };
        let mut names: Vec<&str> =
            doors.iter().filter(|door| door.state == State::Up).map(|door| door.facts.provider.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        let (count, names) = (names.len(), names.join(", "));
        let before = self.census.providers.send_replace(Some(count));
        // A sink may read the doors: no lock is held while it runs.
        drop(doors);
        self.census.events.event(event);
        if before == Some(count) {
            return;
        }
        if count < 3 {
            let line = format!("{count} providers have a ready door. Ready: {names}.");
            self.census.events.event(Event::warn("way.few", line));
        } else if before.is_some_and(|before| before < 3) {
            let line = format!("{count} providers have a ready door again. Ready: {names}.");
            self.census.events.event(Event::info("way.enough", line));
        }
    }
}

/// `door`, whose panic is an end like each other one: it costs neither the
/// door its next try nor the other doors theirs.
async fn guarded(mut door: BoxFuture<'_, Miss>) -> Miss {
    poll_fn(|cx| {
        catch_unwind(AssertUnwindSafe(|| door.as_mut().poll(cx)))
            .unwrap_or_else(|_| Poll::Ready(Miss::Again(Cause::Away, "The door failed inside.".into())))
    })
    .await
}

/// Serve `door`, again after each end, until the owner stops its pair.
async fn work(door: &dyn Door, shared: &Arc<Shared>, seen: &Seen) {
    let (mut tries, mut refusals) = (0, 0);
    loop {
        let up_at = Mutex::new(None);
        let why = guarded(Box::pin(async {
            match timeout(LISTEN, door.listen(shared.clone(), seen.clone())).await {
                Ok(Ok(serve)) => {
                    seen.up();
                    *lock(&up_at) = Some(Instant::now());
                    serve.await
                }
                Ok(Err(why)) => why,
                Err(_) => Miss::Again(Cause::Away, format!("The door did not register within {} s.", LISTEN.as_secs())),
            }
        }))
        .await;
        if let Miss::Over(Cause::Stopped, _) = why {
            seen.tell(State::Down, Some(why), None);
            return seen.census.end(&shared.keeper).await;
        }
        let lasted = lock(&up_at).is_some_and(|at| at.elapsed() >= LIVED);
        if lasted {
            (tries, refusals) = (0, 0);
        }
        let wait = if let Miss::Over(..) = why {
            refusals += 1;
            // The first wait of the backoff is the random part.
            backoff(1).mul_f64(rest(refusals - 1).as_secs_f64())
        } else {
            tries += 1;
            backoff(tries).max(why.wait())
        };
        let earliest = Instant::now() + why.wait();
        seen.tell(State::Down, Some(why), Some(Instant::now() + wait));
        tokio::select! {
            () = sleep(wait) => {}
            () = seen.census.renewed[seen.at].notified() => {
                refusals = 0;
                if earliest > Instant::now() {
                    tokio::time::sleep_until(earliest).await;
                }
            }
        }
    }
}

/// Independent door workers and the number of providers they can reach.
pub struct Stand {
    workers: JoinSet<()>,
    census: Arc<Census>,
}

impl Stand {
    /// Start one independent worker per door. A door that does not register,
    /// or ends, is tried again for ever: after 1 s, 2 s, 4 s and on to 30 s,
    /// each scaled by a random factor, so that the nodes of a relay that was
    /// gone do not come back in one wave. A service that lasted a minute sets
    /// the wait back. A live service has no time limit. The one end of all doors
    /// is a stop of the pair of one of them ([`Stand::stopped`]).
    pub fn start(doors: Vec<Arc<dyn Door>>, shared: Shared, events: Arc<dyn Events>) -> Self {
        let now = Instant::now();
        let health = doors.iter().map(|door| DoorHealth {
            facts: door.facts().clone(),
            state: State::Unknown,
            since: now,
            failure: None,
            next_try: None,
            renewal: None,
        });
        let health = Mutex::new(health.collect());
        let renewed = doors.iter().map(|_| Notify::new()).collect();
        let ending = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared { open: open_until(&ending, shared.open), ..shared });
        let (providers, stopped, closed) = (watch::channel(None).0, watch::channel(false).0, watch::channel(0).0);
        let census = Arc::new(Census { doors: health, renewed, providers, ending, stopped, closed, events });
        // One task forgets the sessions past their deadline, for each door.
        // It ends with the keeper.
        sweep(&shared.keeper, &AtomicBool::new(false));
        let mut workers = JoinSet::new();
        for (at, door) in doors.into_iter().enumerate() {
            let (shared, seen) = (shared.clone(), Seen { census: census.clone(), at });
            workers.spawn(async move {
                let mut stopped = seen.census.stopped.subscribe();
                tokio::select! {
                    biased;
                    _ = stopped.wait_for(|stopped| *stopped) => {}
                    () = work(&*door, &shared, &seen) => {}
                }
                seen.closed();
                seen.census.closed.send_modify(|closed| *closed += 1);
            });
        }
        Self { workers, census }
    }

    /// The number of distinct providers with a door that is up.
    pub fn providers(&self) -> usize {
        self.census.providers.borrow().unwrap_or(0)
    }

    /// Each door, in the order given, with its state.
    pub fn doors(&self) -> Vec<DoorHealth> {
        lock(&self.census.doors).clone()
    }

    /// The door `id` has a new pair or key: end its backoff. A server wait still applies.
    pub fn renew(&self, id: &str) {
        let doors = lock(&self.census.doors);
        doors
            .iter()
            .zip(&self.census.renewed)
            .filter(|(door, _)| door.facts.id == id)
            .for_each(|(_, r)| r.notify_one());
    }

    /// Wait for any provider. Return false if there are no doors, or if the
    /// owner stopped the pair of one before.
    pub async fn ready(&self) -> bool {
        if self.workers.is_empty() {
            return false;
        }
        let mut providers = self.census.providers.subscribe();
        tokio::select! {
            biased;
            () = self.stopped() => false,
            count = providers.wait_for(|count| count.is_some_and(|n| n > 0)) => count.is_ok(),
        }
    }

    /// Wait until the owner stopped the pair of a door and each door is closed
    /// for it: the relay, DERP and iroh alike. No door comes back, also not with a new
    /// pair: the program ends, or starts a new stand. The door that heard the
    /// stop shows it in [`Stand::doors`] first; then each session of the keeper
    /// ends, and the other doors stand 3 s for the last words.
    pub async fn stopped(&self) {
        let doors = self.census.renewed.len();
        let _ = self.census.stopped.subscribe().wait_for(|stopped| *stopped).await;
        let _ = self.census.closed.subscribe().wait_for(|closed| *closed == doors).await;
    }

    /// Cancel the workers and wait for their listeners to drop.
    pub async fn stop(mut self) {
        self.workers.shutdown().await;
    }
}
