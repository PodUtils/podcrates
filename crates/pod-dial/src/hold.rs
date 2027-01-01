//! The connection that waits ahead: opened, watched, proved again, renewed, and
//! given to one caller.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pod_core::backoff::backoff;
use pod_core::{Class, Stage};
use pod_ws::close::{close_code_and_reason, code};
use pod_ws::frame::OPCODE_CLOSE;
use pod_ws::wake::{Reading, TICK, Wake};
use pod_ws::{First, SessionError};
use tokio::sync::{Notify, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::Error;
use crate::session::{self, Bad, Done, Layered};
use crate::target::{Asks, Dialed, Inner, Session, event};
use crate::watch::PING;

/// The times of a connection that waits, which the caller sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ahead {
    /// With no frame of the server for this time, the connection is dead: 60 s.
    /// The default of `podportal` is a ping each 20 s.
    pub silent: Duration,
    /// A new connection takes the place of one of this age: 24 minutes. The
    /// default of `podportal` ends one after 30.
    pub renew: Duration,
}

impl Default for Ahead {
    fn default() -> Ahead {
        Ahead { silent: Duration::from_secs(60), renew: Duration::from_secs(24 * 60) }
    }
}

/// The times of one target.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Times {
    pub(crate) ahead: Ahead,
    /// The time between two runs of the proof, where the config has one. A
    /// connection whose proof is older than two of them is given to nobody.
    pub(crate) prove: Option<Duration>,
}

/// The pause after a proof or a renewal that failed for now.
const PAUSE: Duration = Duration::from_secs(5);

/// A connection that waited for this time was a good one: the next dial after
/// its loss comes soon.
const STEADY: Duration = Duration::from_secs(60);

/// The longest wait that a server can ask for. A wrong clock or a wrong answer
/// must not end the connections ahead for ever.
const WAIT_MOST: Duration = Duration::from_secs(300);

/// The time for the Close of a connection that nobody needs.
const CLOSE: Duration = Duration::from_secs(1);

/// The place of the one connection that waits.
#[derive(Default)]
pub(crate) struct Place {
    waiting: Mutex<Option<Waiting>>,
    /// A caller took the connection.
    taken: Notify,
    /// The one [`Held`] that has the place.
    held: tokio::sync::Mutex<()>,
    pub(crate) times: Times,
}

struct Waiting {
    session: Session,
    /// The session that outlives this WebSocket, where the server keeps one.
    layer: Option<Layered>,
    since: Instant,
    proved: Instant,
    /// The count of the changes for the user before it.
    changes: u64,
    /// The last look at the clocks.
    wake: Wake,
}

/// A target that keeps a connection ahead. Its drop closes the connection.
pub struct Held {
    task: Option<JoinHandle<Error>>,
    /// Its drop ends the task.
    _alive: oneshot::Sender<()>,
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Held(..)")
    }
}

impl Held {
    pub(crate) fn start(inner: Arc<Inner>) -> Held {
        let (alive, mut gone) = oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            let left = || Error::lost("the caller needs no connection ahead");
            let _place = tokio::select! {
                place = inner.place.held.lock() => place,
                _ = &mut gone => return left(),
            };
            let ended = tokio::select! {
                ended = inner.holding() => ended,
                _ = &mut gone => left(),
            };
            let waiting = inner.place.lock().take();
            if let Some(waiting) = waiting {
                close(waiting).await;
            }
            ended
        });
        Held { task: Some(task), _alive: alive }
    }

    /// Until no connection can be kept, and why: the credentials were refused,
    /// the proof failed, the config is wrong, or the server lets none wait
    /// (`not_ahead`). A failure that can pass is an event, and the dial comes
    /// again.
    pub async fn ended(&mut self) -> Error {
        let Some(task) = &mut self.task else { return std::future::pending().await };
        let ended = task.await;
        self.task = None;
        ended.unwrap_or_else(|_| Error::lost("the runtime of the caller stopped"))
    }
}

impl Place {
    pub(crate) fn new(times: Times) -> Place {
        Place { times, ..Place::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Waiting>> {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Take `session` out, if it still waits.
    fn remove(&self, session: &Session) -> Option<Waiting> {
        self.lock().take_if(|waiting| Arc::ptr_eq(&waiting.session, session))
    }
}

/// The pause before the dial after `tries` failures, of which `e` is the last.
fn pause(tries: u32, e: &Error) -> Duration {
    backoff(tries).max(e.wait().unwrap_or_default().min(WAIT_MOST))
}

/// What ended the wait of a connection.
enum Over {
    Taken,
    Lost(Error),
    /// It still waits: its proof or its renewal failed for now.
    Later(Error),
    /// No connection can be kept.
    Final(Error),
}

impl Inner {
    /// The connection that waits, for one caller: none that is silent, that
    /// waited through a sleep of the host, or whose proof is old.
    pub(crate) fn taken(&self) -> Option<(Session, Option<Layered>)> {
        let times = &self.place.times;
        let mut place = self.place.lock();
        let good = place.as_ref().is_some_and(|waiting| {
            // The look of the task can be a second away.
            let slept = { waiting.wake }.tick(Reading::now()).is_some();
            let proved = times.prove.is_none_or(|prove| waiting.proved.elapsed() < 2 * prove);
            let right = self.config.account.over(waiting.changes).is_none();
            !slept && proved && right && waiting.session.last_heard().elapsed() < times.ahead.silent
        });
        let waiting = if good { place.take() } else { None }?;
        drop(place);
        self.place.taken.notify_one();
        Some((waiting.session, waiting.layer))
    }

    /// Keep a connection in the place until that cannot be done.
    async fn holding(self: &Arc<Inner>) -> Error {
        let mut tries = 0;
        loop {
            let dialed = match self.ahead().await {
                Ok(dialed) => dialed,
                Err(e) if e.again() => {
                    tries += 1;
                    self.warn(event::FAILED, &e);
                    sleep(pause(tries, &e)).await;
                    continue;
                }
                Err(e) => return e,
            };
            self.put(dialed);
            self.say(event::WAITING, "a connection waits ahead");
            let since = Instant::now();
            match self.over().await {
                Over::Taken => tries = 0,
                Over::Lost(e) | Over::Later(e) => {
                    self.warn(event::LOST, &e);
                    tries = if since.elapsed() < STEADY { tries + 1 } else { 1 };
                    sleep(backoff(tries)).await;
                }
                Over::Final(e) => {
                    self.warn(event::LOST, &e);
                    return e;
                }
            }
        }
    }

    /// A new session that waits for its first byte.
    async fn ahead(self: &Arc<Inner>) -> Result<Dialed, Error> {
        let dialed = self.dial(Asks::Lazy).await?;
        if !dialed.lazy {
            close(waiting(dialed)).await;
            let words = "the server dials each target at once, so no connection can wait for one";
            return Err(Error::new("not_ahead", Stage::WebSocket, Class::Config, words));
        }
        Ok(dialed)
    }

    fn put(&self, dialed: Dialed) {
        *self.place.lock() = Some(waiting(dialed));
    }

    /// Until the connection in the place is over. It is proved and renewed.
    async fn over(self: &Arc<Inner>) -> Over {
        let times = self.place.times;
        // A proof or a renewal that failed for now comes again after a pause.
        let mut pauses = [None; 2];
        loop {
            let Some((session, since, proved, changes)) = self.place.lock().as_ref().map(|w| {
                let done = w.layer.as_ref().map(|layer| layer.done.clone());
                ((w.session.clone(), done), w.since, w.proved, w.changes)
            }) else {
                return Over::Taken;
            };
            let due = [proved + times.prove.unwrap_or_default(), since + times.ahead.renew];
            let [prove, renew] = [0, 1].map(|step| pauses[step].unwrap_or(due[step]));
            let step = tokio::select! {
                biased;
                over = self.lost(&session) => return over,
                e = self.config.account.until_over(changes) => return self.not_right(&session, e).await,
                () = sleep_until(prove), if times.prove.is_some() => 0,
                () = sleep_until(renew) => 1,
            };
            let done = if step == 0 { self.proved(&session).await } else { self.renewed(&session).await };
            pauses[step] = match done {
                Ok(()) => None,
                Err(Over::Later(e)) => {
                    self.warn(event::FAILED, &e);
                    Some(Instant::now() + PAUSE)
                }
                Err(over) => return over,
            };
        }
    }

    /// The connection is one of a sign-in that ended: it is closed. After "signed
    /// out", no other one can be had.
    async fn not_right(&self, session: &Watched, e: Error) -> Over {
        if let Some(waiting) = self.place.remove(&session.0) {
            close(waiting).await;
        }
        if e.signed_out() { Over::Final(e) } else { Over::Lost(e) }
    }

    /// Prove the right to `session` again. A proof that fails for good closes
    /// it.
    async fn proved(&self, session: &Watched) -> Result<(), Over> {
        let proved = tokio::select! {
            biased;
            over = self.lost(session) => return Err(over),
            proved = self.prove() => proved,
        };
        match proved {
            Ok(proved) => {
                if let Some(waiting) = self.place.lock().as_mut() {
                    waiting.proved = proved;
                }
                Ok(())
            }
            Err(e) if e.again() => Err(Over::Later(e)),
            Err(e) => {
                if let Some(waiting) = self.place.remove(&session.0) {
                    close(waiting).await;
                }
                Err(Over::Final(e))
            }
        }
    }

    /// Put a new connection in the place of `old`, which waits until then. The
    /// new one is needed too when the old one goes in that time.
    async fn renewed(self: &Arc<Inner>, old: &Watched) -> Result<(), Over> {
        let mut dial = std::pin::pin!(self.ahead());
        let mut waits = true;
        let dialed = loop {
            tokio::select! {
                biased;
                dialed = &mut dial => break dialed,
                over = self.lost(old), if waits => {
                    waits = false;
                    if let Over::Lost(e) = over {
                        self.warn(event::LOST, &e);
                    }
                }
            }
        };
        match dialed {
            Ok(dialed) => {
                let gone = self.place.remove(&old.0);
                self.put(dialed);
                self.say(event::RENEWED, "a new connection waits ahead");
                if let Some(gone) = gone {
                    close(gone).await;
                }
                Ok(())
            }
            Err(e) if e.again() => Err(Over::Later(e)),
            Err(e) => {
                if let Some(old) = self.place.remove(&old.0) {
                    close(old).await;
                }
                Err(Over::Final(e))
            }
        }
    }

    /// Until `session` is taken, or its connection ended. It is then not in the
    /// place.
    async fn lost(&self, (session, done): &Watched) -> Over {
        loop {
            let ended = tokio::select! {
                biased;
                () = self.place.taken.notified() => None,
                ended = watched(session, done.clone()) => Some(ended),
                slept = self.looked(session) => Some(slept),
            };
            let waits = match ended {
                Some(e) if self.place.remove(session).is_some() => return Over::Lost(e),
                Some(_) => false,
                // The word can be of the connection before this one.
                None => self.place.lock().as_ref().is_some_and(|waiting| Arc::ptr_eq(&waiting.session, session)),
            };
            if !waits {
                return Over::Taken;
            }
        }
    }

    /// Look at the clocks each second, until the server was silent for too long
    /// or the host slept.
    async fn looked(&self, session: &Session) -> Error {
        let silent = self.place.times.ahead.silent;
        let mut asked = Instant::now();
        loop {
            sleep(TICK).await;
            let late = self.place.lock().as_mut().and_then(|waiting| waiting.wake.tick(Reading::now()));
            if late.is_some() {
                return Error::lost("the host slept while the connection waited");
            }
            if session.last_heard().max(asked).elapsed() >= PING {
                asked = Instant::now();
                let _ = timeout(Duration::ZERO, session.send_ping(b"")).await;
            }
            if session.last_heard().elapsed() >= silent {
                return Error::lost(format!("the server was silent for {} s", silent.as_secs()));
            }
        }
    }
}

/// A connection that waits, and the end of its session where the server keeps one.
type Watched = (Session, Option<Done>);

fn waiting(dialed: Dialed) -> Waiting {
    let Dialed { session, layer, proved, changes, .. } = dialed;
    Waiting { session, layer, since: Instant::now(), proved, changes, wake: Wake::new(Reading::now()) }
}

/// Until the connection of `session` ended. The pings are answered.
async fn watched(session: &Session, done: Option<Done>) -> Error {
    if let Some(mut done) = done {
        return match session::ended(&mut done).await {
            Ok(()) => Error::lost("the server ended the session"),
            Err(Bad::Closed(code, reason)) => Error::closed(Some(code), &reason),
            Err(Bad::Lost(e)) => e,
        };
    }
    match session.first_data().await {
        Ok(First::Closed) => match session.read_frame().await {
            Ok(frame) if frame.opcode == OPCODE_CLOSE => {
                let (code, reason) = close_code_and_reason(&frame.payload);
                Error::closed(code, &reason)
            }
            other => Error::session(&other.err().unwrap_or(SessionError::ClosedWithoutClose("no Close".into()))),
        },
        Ok(First::Data) => Error::lost("the server sent data on a connection that waits"),
        Err(e) => Error::session(&e),
    }
}

/// Close a session that nobody needs.
async fn close(waiting: Waiting) {
    let Waiting { session, layer, .. } = waiting;
    if let Some(layer) = layer {
        // Its own end, so that the server keeps nothing for it.
        let mut done = layer.done.clone();
        drop(layer);
        let _ = timeout(CLOSE, session::ended(&mut done)).await;
    }
    let _ = timeout(CLOSE, session.send_close(code::NORMAL, "")).await;
}

#[cfg(test)]
#[path = "hold_tests.rs"]
mod tests;
