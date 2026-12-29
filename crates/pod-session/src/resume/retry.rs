//! The attempts after a link loss.

use super::*;

/// New links after a loss, with the backoff, until one resumes the session or
/// the deadline passes. `unsaid` is a loss not said yet: it comes before the
/// next step said, or once the resume outlasts [`LOSS_GRACE`]; a far end that
/// forgot a session whose application ended had its `CLOSE`, and then no
/// loss was. Without `bounds`, `connect` bounds its own roads ([`Roads`]).
#[allow(clippy::too_many_arguments)]
pub(super) async fn resume_loop<L, C, F, N>(
    ended: &Ended,
    established: &Established,
    carry: &mut Carry,
    settings: Settings,
    (connect, bounds): (&mut C, bool),
    note: &mut N,
    mut unsaid: Option<Note>,
    entropy: &mut (dyn Entropy + Send),
) -> Resumed<L>
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    C: FnMut(&Ended) -> F,
    F: Future<Output = Next<L>>,
    N: FnMut(Note),
{
    let lost = Instant::now();
    // The wall clock too: it counts a sleep of the host, which the monotonic
    // clock may not.
    let lost_wall = (settings.wall_clock)();
    // As long as the far end keeps the session, or less when the user asked.
    let wait = client_wait(&settings, established.peer_deadline);
    let deadline = lost + wait;
    let say_at = lost + LOSS_GRACE;
    let mut attempt = 0u32;
    let (cause, reason) = loop {
        attempt += 1;
        let bound = Duration::from_secs(6 << (attempt - 1).min(2));
        let first = async {
            match connect(ended).await {
                Next::Link(link) | Next::SameRelay(link) => greeted(link).await,
                Next::Retry(why) => Err(Failed::Again(why)),
                Next::Stop(why) => Err(Failed::Stopped(why)),
            }
        };
        let start = Instant::now();
        let resume = async {
            let first_until = if bounds { deadline.min(Instant::now() + bound) } else { deadline };
            let new = tokio::time::timeout_at(first_until, first)
                .await
                .map_err(|_| Failed::Again(format!("no first byte within {} s", start.elapsed().as_secs())))??;
            let handshake = async {
                let shaken = prove(new, established, &carry.state, settings, entropy, false).await?;
                resend(shaken, carry).await
            };
            let until = deadline.min(Instant::now() + client::HANDSHAKE_LIMIT);
            tokio::time::timeout_at(until, handshake)
                .await
                .map_err(|_| Failed::Again("the new link's handshake took too long".into()))?
        };
        let why = match waiting(resume, say_at, &mut unsaid, note).await {
            Ok((new, new_decoder, resent)) => {
                say_lost(&mut unsaid, note);
                note(Note::Resumed { resent, after: lost.elapsed() });
                return Resumed::On(new, new_decoder);
            }
            Err(Failed::Again(why)) => why,
            // The peer forgot the session after it received our CLOSE.
            Err(Failed::Forgotten(_)) if carry.closing() => return Resumed::Over(End::LocalEnd),
            Err(Failed::Forgotten(why)) => {
                let kept = established.peer_deadline.unwrap_or(settings.resume_deadline);
                let gone = away(lost_wall, (settings.wall_clock)(), lost.elapsed());
                break (GiveUp::UnknownSession, forgotten(&why, kept, &gone));
            }
            Err(failed) => break (failed.cause(), failed.reason()),
        };
        // Scale the whole random band so late retries still spread out.
        let pause =
            if attempt < 3 { pod_core::backoff::backoff(attempt) } else { pod_core::backoff::backoff(3) * 5 / 6 };
        if Instant::now() + pause >= deadline {
            break (GiveUp::WindowEnded, format!("no new link within {} s: {why}", wait.as_secs()));
        }
        say_lost(&mut unsaid, note);
        note(Note::Retry { why, wait: pause });
        tokio::time::sleep(pause).await;
    };
    // The loss, then the end that it came to.
    say_lost(&mut unsaid, note);
    Resumed::Over(End::GaveUp(GaveUp { cause, reason }))
}

/// Say the loss that waits, if one does.
pub(super) fn say_lost<N: FnMut(Note)>(unsaid: &mut Option<Note>, note: &mut N) {
    if let Some(lost) = unsaid.take() {
        note(lost);
    }
}

/// `step`; a loss that waits is said at `say_at` if the step is not over by
/// then: a resume that takes longer than a far end's first answer is one
/// worth a line.
async fn waiting<T, N: FnMut(Note)>(
    step: impl Future<Output = T>,
    say_at: Instant,
    unsaid: &mut Option<Note>,
    note: &mut N,
) -> T {
    tokio::pin!(step);
    if unsaid.is_some() {
        tokio::select! {
            done = &mut step => return done,
            () = tokio::time::sleep_until(say_at) => say_lost(unsaid, note),
        }
    }
    step.await
}
