//! The client's session across links. When a link is lost,
//! the caller gives a new one (a new relay connection, through any relay
//! host or road), the handshake proves the session's secret, and each side
//! sends again from the other's received offset. SSH above sees no gap.
//!
//! A `CLOSE` or a `REFUSE` ends the session; each other loss is resumed,
//! with a backoff between attempts, until the deadline. The caller decides,
//! from what the transport said (a relay's close code), whether a loss may
//! be resumed at all. A `CLOSE` that its link lost goes again on the next.
//!
//! Before a link meets the relay's limits, the session moves: a new link is
//! opened, and its far end greets, while the old one holds: it takes no new
//! bytes of the application and acknowledges no new bytes, so that it stays
//! under the relay's cap (`pump::Hold`), and a move that fails lifts the
//! hold. Then the old one stops at a record boundary and says `RETIRE`,
//! and only then does the new link's handshake take the offsets. An offset
//! taken earlier could fall behind the acknowledgements that the old link
//! still carried, and ask for bytes that the other side no longer keeps.
//! A link that went silent gets a spare link beside it in the same
//! way, which takes the session when it greets first (podssh T-305, `beside`).

use std::future::Future;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::Settings;
use super::beside::{self, Beside, Plan, failure};
use super::client::{self, Client, ClientError, Outcome};
use super::deadline::{away, client_wait, forgotten};
use super::decode::Decoder;
use super::early;
use super::handshake::{Ask, ClientHandshake, Established, HandshakeError};
use super::link::Link;
use super::pump::{self, Carry, End, Ended, GaveUp, GiveUp, Watch};
use super::record::{RefuseCode, kind};
use super::secret::{Entropy, Secret};

mod cap;
mod next;
mod note;
mod retry;
mod roads;
use retry::{resume_loop, say_lost};

pub use cap::{after_mark, move_under};
pub use next::Next;
pub use note::Note;
pub use roads::Roads;
use roads::prepare_better;

/// The default time both ends keep a session after a loss.
pub const RESUME_DEADLINE: Duration = Duration::from_secs(600);
/// The bytes of a link, both ways, at which the session moves by default:
/// 75 % of 64 MiB, the cap of a relay that a client does not know, so the
/// bytes in flight and a second try fit in the rest (the decision of podssh
/// T-155); [`move_under`] gives the largest.
pub const MOVE_BYTES: u64 = 48 << 20;
/// The age of a link at which the session moves: an hour under the relay's
/// 12 h.
pub const MOVE_AGE: Duration = Duration::from_secs(11 * 3600);
/// How long a `REFUSE` may take to go out before the link is dropped.
const REFUSE_WAIT: Duration = Duration::from_secs(5);
/// How long a resume after a `CLOSE` with no answer goes on before its loss
/// is said: a first new link learns sooner whether the far end had the
/// `CLOSE`, as a spare opens after a question waited as long at most.
const LOSS_GRACE: Duration = beside::SPARE_AFTER;

/// Why a resume on a new link failed.
#[derive(Debug)]
pub(super) enum Failed {
    /// Worth another attempt: the link failed, or took too long.
    Again(String),
    /// The far end cannot resume the session.
    Final(String),
    /// The caller ended the attempts.
    Stopped(String),
    /// The far end does not know the session (any more): it ended there, or
    /// its deadline passed.
    Forgotten(String),
}

impl Failed {
    pub(super) fn reason(self) -> String {
        match self {
            Failed::Again(why) | Failed::Final(why) | Failed::Stopped(why) | Failed::Forgotten(why) => why,
        }
    }

    /// The cause of a failure that ends the session: `Forgotten` is the far
    /// end that does not know it, each other one a refusal.
    fn cause(&self) -> GiveUp {
        match self {
            Failed::Forgotten(_) => GiveUp::UnknownSession,
            Failed::Stopped(_) => GiveUp::Stopped,
            Failed::Again(_) | Failed::Final(_) => GiveUp::Refused,
        }
    }
}

/// A new link whose far end greeted: the bytes read so far, the `GREETING`
/// first.
pub(super) struct Greeted<L> {
    pub(super) link: L,
    pub(super) first: Vec<u8>,
    /// Whether it goes over the relay of the link that it replaces.
    pub(super) same_relay: bool,
}

/// A new link past its handshake, its bytes to send again not yet chosen.
struct Shaken<L> {
    link: L,
    decoder: Decoder,
    peer_received: u64,
}

/// A voluntary move proves the session before it releases the old link.
enum Candidate<L> {
    Greeted(Greeted<L>),
    Confirmed(Shaken<L>),
}

/// What came of the resumes after a loss.
enum Resumed<L> {
    /// A new link carries the session.
    On(L, Decoder),
    /// The session is over, with this end.
    Over(End),
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Carry the session of `client` between `app` and its links until it ends.
/// `connect` is asked for a new link after each loss, with the end of the
/// lost one, and for a move or a spare link beside a silent one, with
/// [`End::Moving`]; `note` hears of each loss, attempt, resume, move and
/// spare. With no layer at the far end, the bytes pass as they are, on the
/// first link only; a session that ends with its link has its first
/// link alone too. `note` also hears of each wait of a link that holds
/// ([`Note::Stall`]).
pub async fn run<L, A, C, F, N>(
    client: Client<L>,
    app: A,
    connect: C,
    note: N,
    entropy: &mut (dyn Entropy + Send),
) -> Outcome
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    A: AsyncRead + AsyncWrite + Unpin + Send,
    C: FnMut(&Ended) -> F,
    F: Future<Output = Next<L>>,
    N: FnMut(Note),
{
    run_with_offers(client, app, connect, note, entropy, None).await
}

/// Carry the session as in [`run`], for a caller that races roads of its own
/// ([`Roads`]): it may offer probes of a better road while the current link
/// carries bytes, and it bounds each attempt of `connect` itself.
pub async fn run_with_offers<L, A, C, F, N>(
    client: Client<L>,
    mut app: A,
    mut connect: C,
    mut note: N,
    entropy: &mut (dyn Entropy + Send),
    roads: Option<Roads<L>>,
) -> Outcome
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    A: AsyncRead + AsyncWrite + Unpin + Send,
    C: FnMut(&Ended) -> F,
    F: Future<Output = Next<L>>,
    N: FnMut(Note),
{
    // A dial can be large. Keep it out of the spare and retry futures
    // even while the caller builds them on the stack.
    let mut connect = |ended: &Ended| Box::pin(connect(ended));
    let mut parts = client.into_parts();
    // `--no-resume`: no resume, no move and no spare link.
    let layer = if parts.settings.resumes { parts.layer.take() } else { None };
    let Some((mut decoder, established)) = layer else {
        return Client::from_parts(parts).run(app).await;
    };
    let settings = parts.settings;
    let hearing = parts.hearing;
    let (mut offers, of_road) = roads.map(|roads| (roads.offers, roads.settings)).unzip();
    let mut link = parts.link;
    let mut carry = Carry::new(early::link(&settings, &established, &parts.sent)).with_hearing(hearing.clone());
    if !lock(&carry.state).acknowledges() {
        offers = None;
    }
    let moves = lock(&carry.state).moves();
    let heartbeat = lock(&carry.state).heartbeat();
    let mut spare_wait = beside::SpareWait::default();
    // The number of the relay of this link, for its pace: a new one for each
    // link but that of a move over the same relay.
    let mut road = 1;
    let mut eligible = None;
    loop {
        // The steps of the watch beside the link and of the waits of the
        // link, said as they come.
        let (said, mut steps) = mpsc::unbounded_channel();
        // The limits are those of the road that carries the session now.
        let own = of_road.as_ref().map_or(settings, |of_road| of_road(settings));
        let watch =
            Watch::moving_at(if moves { own.move_bytes } else { 0 }).settled(&own).over(road).noting(said.clone());
        // The first link carried these with its `OPEN`.
        watch.count(std::mem::take(&mut parts.sent).len() as u64);
        let started = Instant::now();
        // Each new link needs fresh offers. A loss keeps the cooldown.
        let mut since = eligible.map(|at: Instant| at.max(started));
        eligible = Some(since.unwrap_or(started));
        let state = carry.state.clone();
        // A session whose `CLOSE` is due is closing: it goes on the link that
        // it has, with no new link beside it; an `END` is not.
        let closing = carry.closing();
        let (ended, candidate) = {
            // Each part of the driver is on the heap, one time for each link: all
            // of them in one future overflow the stack of a small thread.
            let mut pump = Box::pin(pump::run(&mut app, link, decoder, &mut carry, &watch));
            // A new link beside this one, greeted while this one goes on: a
            // move before the relay's limits, or a spare when it went silent.
            let plan = Plan {
                moves,
                spares: settings.spare_links,
                heartbeat,
                move_at: started + own.move_age,
                closing,
                wait: spare_wait,
                watch: &watch,
                state: &state,
                hearing: &hearing,
                said: &said,
            };
            let mut beside = Box::pin(beside::next(plan, &mut connect));
            'watch: loop {
                let mut candidate = Box::pin(beside::better::candidate(&mut offers, since));
                loop {
                    tokio::select! {
                        ended = &mut pump => break 'watch (ended, None),
                        (new, taken) = &mut candidate, if !closing && !watch.app_ended.load(Ordering::SeqCst) => {
                            if watch.app_ended.load(Ordering::SeqCst) {
                                watch.moves_end();
                                break 'watch ((&mut pump).await, None);
                            }
                            // The old link carries the session while the new one proves
                            // itself, so a far end that never answers costs it nothing.
                            let mut prepare = Box::pin(tokio::time::timeout(
                                beside::better::CONFIRM_WAIT,
                                prepare_better(new, &established, &state, settings, entropy),
                            ));
                            let result = loop {
                                tokio::select! {
                                    ended = &mut pump => break 'watch (ended, None),
                                    Some(step) = steps.recv() => note(step),
                                    result = &mut prepare => break result,
                                }
                            };
                            eligible = Some(Instant::now() + beside::BETTER_EVERY);
                            since = eligible;
                            match result {
                                Ok(Ok(shaken)) => {
                                    taken.into_iter().for_each(|taken| taken());
                                    // Retired, as at a move: a leg dropped under the node's
                                    // bytes can end the node's whole socket at a relay.
                                    watch.retire.store(true, Ordering::SeqCst);
                                    watch.stop.notify_one();
                                    let ended = (&mut pump).await;
                                    break 'watch (ended, Some((Beside::Better, Candidate::Confirmed(shaken))));
                                }
                                Ok(Err(failed)) => note(failure(Beside::Better, failed.reason())),
                                Err(_) => note(failure(Beside::Better, "the new link did not confirm in time".into())),
                            }
                            continue 'watch;
                        }
                        Some(step) = steps.recv() => note(step),
                        (why, greeted) = &mut beside => {
                            // The application ended while the new link greeted:
                            // the session closes on the old one, with no hold,
                            // also at the bytes' mark.
                            if closing || watch.app_ended.load(Ordering::SeqCst) {
                                watch.moves_end();
                                break 'watch ((&mut pump).await, None);
                            }
                            // The old link stops at a record boundary, and a move
                            // retires it; a spare's old link carries nothing to
                            // say it to. The new one's handshake then takes the
                            // offsets.
                            watch.retire.store(why == Beside::Move, Ordering::SeqCst);
                            watch.stop.notify_one();
                            break 'watch ((&mut pump).await, Some((why, Candidate::Greeted(greeted))));
                        }
                    }
                }
            }
        };
        while let Ok(step) = steps.try_recv() {
            note(step);
        }
        let bytes = watch.bytes.load(Ordering::Relaxed);
        // A spare that takes the session says the loss before its resume,
        // and a loss is said once.
        let mut lost_said = false;
        if let Some((why, candidate)) = candidate
            && ended.end.resumable()
        {
            // A spare that takes the session is a resume after a loss.
            let lost = Instant::now();
            let same = why == Beside::Move && matches!(&candidate, Candidate::Greeted(g) if g.same_relay);
            if let Beside::Spare(quiet) = why {
                let why = format!("the link said nothing for {} s, and a spare link answered", quiet.as_secs());
                note(Note::Lost { why });
                lost_said = true;
            }
            let resumed = Box::pin(async {
                let shaken = match candidate {
                    Candidate::Greeted(new) => prove(new, &established, &carry.state, settings, entropy, false).await?,
                    Candidate::Confirmed(shaken) => shaken.moved(&carry.state),
                };
                resend(shaken, &mut carry).await
            });
            match tokio::time::timeout(client::HANDSHAKE_LIMIT, resumed).await {
                Ok(Ok((new, new_decoder, resent))) => {
                    // The far end's `ACCEPT` answers each question.
                    hearing.heard();
                    spare_wait.after(why, &carry.state);
                    road += u64::from(!same);
                    note(match why {
                        Beside::Move | Beside::Better => Note::Moved { bytes, age: started.elapsed(), resent },
                        Beside::Spare(_) => Note::Resumed { resent, after: lost.elapsed() },
                    });
                    link = new;
                    decoder = new_decoder;
                    continue;
                }
                // This side's `CLOSE` went, and the far end forgot the
                // session: it had the `CLOSE`, and its answer was lost.
                Ok(Err(Failed::Forgotten(_))) if carry.closing() => {
                    let _ = app.shutdown().await;
                    let end = End::LocalEnd;
                    return Outcome::Layer(Ended { end, received: ended.received, sent: ended.sent });
                }
                Ok(Err(failed @ (Failed::Final(_) | Failed::Stopped(_) | Failed::Forgotten(_)))) => {
                    let cause = failed.cause();
                    return gave_up(&mut app, GaveUp { cause, reason: failed.reason() }, &ended).await;
                }
                // The old link is gone: the session goes on as after a
                // loss.
                Ok(Err(Failed::Again(why_not))) => note(after_stop(why, why_not)),
                Err(_) => note(after_stop(why, "the new link's handshake took too long".into())),
            }
        }
        if !ended.end.resumable() {
            let _ = app.shutdown().await;
            return Outcome::Layer(ended);
        }
        // A resume is a question too: the far end is silent until a new
        // link carries its bytes.
        carry.hearing().asked();
        // A `CLOSE` with no answer is most often one that the far end had,
        // its answer gone with the link: that loss waits until the resume
        // says whether the session goes on.
        let mut unsaid = (!lost_said).then(|| Note::Lost { why: ended.end.loss() });
        if !matches!(ended.end, End::Closing) {
            say_lost(&mut unsaid, &mut note);
        }
        let bounds = of_road.is_none();
        let resumed = Box::pin(resume_loop(
            &ended,
            &established,
            &mut carry,
            settings,
            (&mut connect, bounds),
            &mut note,
            unsaid,
            entropy,
        ));
        match resumed.await {
            Resumed::On(new, new_decoder) => {
                road += 1;
                hearing.heard();
                link = new;
                decoder = new_decoder;
            }
            Resumed::Over(end) => {
                let _ = app.shutdown().await;
                return Outcome::Layer(Ended { end, received: ended.received, sent: ended.sent });
            }
        }
    }
}

/// The step that says that the new link beside the old one failed after the
/// old one stopped: a move's failure, or, for a spare, whose loss is said,
/// the next attempt, at once.
fn after_stop(why: Beside, why_not: String) -> Note {
    match why {
        Beside::Move | Beside::Better => failure(why, why_not),
        Beside::Spare(_) => Note::Retry { why: why_not, wait: Duration::ZERO },
    }
}

async fn gave_up<A: AsyncWrite + Unpin>(app: &mut A, why: GaveUp, ended: &Ended) -> Outcome {
    let _ = app.shutdown().await;
    Outcome::Layer(Ended { end: End::GaveUp(why), received: ended.received, sent: ended.sent })
}

/// The far end's first bytes on a new link: a `GREETING`, as on the first
/// link, else the far end no longer speaks the layer.
pub(super) async fn greeted<L>(mut link: L) -> Result<Greeted<L>, Failed>
where
    L: AsyncRead + Unpin,
{
    let mut buf = vec![0u8; crate::handshake::READ];
    let n = link.read(&mut buf).await.map_err(|e| Failed::Again(format!("the new link failed: {e}")))?;
    if n == 0 {
        return Err(Failed::Again("the new link ended before the far end greeted".into()));
    }
    if buf[0] != kind::GREETING {
        return Err(Failed::Final("the far end no longer offers the resumable layer".into()));
    }
    buf.truncate(n);
    Ok(Greeted { link, first: buf, same_relay: false })
}

/// The resume's handshake on a greeted link: the received offset is taken
/// now, once no other link carries the session to this side, and the far
/// end proves the secret in turn.
async fn prove<L>(
    greeted: Greeted<L>,
    established: &Established,
    state: &Arc<Mutex<Link>>,
    settings: Settings,
    entropy: &mut (dyn Entropy + Send),
    better: bool,
) -> Result<Shaken<L>, Failed>
where
    L: AsyncRead + AsyncWrite + Unpin,
{
    let Greeted { mut link, mut first, .. } = greeted;
    let received = lock(state).received();
    let ask = Ask::Resume { id: established.id, secret: Secret::from_bytes(*established.secret.bytes()), received };
    let mut names = settings.names();
    names.retain(|name| *name != beside::better::FEATURE);
    if better {
        names.push(beside::better::FEATURE);
    }
    let (handshake, open) = ClientHandshake::start(ask, &names, entropy)
        .map_err(|e| Failed::Final(format!("the resume could not start: {e}")))?;
    let mut decoder = Decoder::new();
    decoder.push(&first);
    first.resize(crate::handshake::READ, 0);
    let open = open.to_bytes().map_err(|e| Failed::Final(e.to_string()))?;
    match client::shake(&mut link, &mut decoder, handshake, open, &mut first).await {
        Ok(resumed) => Ok(Shaken { link, decoder, peer_received: resumed.peer_received }),
        Err(ClientError::Handshake(e @ HandshakeError::Refused { code: RefuseCode::UNKNOWN_SESSION, .. })) => {
            Err(Failed::Forgotten(format!("the far end did not resume the session: {e}")))
        }
        Err(ClientError::Handshake(e @ (HandshakeError::Refused { .. } | HandshakeError::BadProof))) => {
            Err(Failed::Final(format!("the far end did not resume the session: {e}")))
        }
        Err(e) => Err(Failed::Again(e.to_string())),
    }
}

/// The bytes from the far end's received offset on, for the new link to
/// send again, once no other link carries the session: the link, its
/// decoder, and the count to send again. The new link's pump sends them
/// while it reads, as the far end sends its own. An offset that this side
/// no longer keeps ends the session, and the far end hears why.
async fn resend<L>(shaken: Shaken<L>, carry: &mut Carry) -> Result<(L, Decoder, u64), Failed>
where
    L: AsyncWrite + Unpin,
{
    let Shaken { mut link, decoder, peer_received } = shaken;
    let mut again = Vec::new();
    let resent = lock(&carry.state).resume(peer_received, &mut again);
    match resent {
        Ok(resent) => {
            carry.send_again(again);
            Ok((link, decoder, resent))
        }
        Err(not_kept) => {
            let _ = tokio::time::timeout(REFUSE_WAIT, client::send(&mut link, &not_kept.refusal())).await;
            Err(Failed::Final(not_kept.to_string()))
        }
    }
}
