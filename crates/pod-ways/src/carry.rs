//! The session over the roads: each loss, each move and its end.

use std::time::Duration;

use pod_core::BoxedIo;
use pod_session::client::{Client, Outcome};
use pod_session::resume::{Next, Note, Roads, run_with_offers};
use pod_session::{End, Ended, Entropy, GiveUp, Settings};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::{Cause, Miss, Ways};

/// How long the end of a session waits for the last bytes of its road.
const SETTLE: Duration = Duration::from_secs(2);

impl Ways {
    /// Carry `app` in the session of `client`, which started on a stream of
    /// [`Ways::link`], until it ends. After a loss the roads race again until
    /// the session's deadline: no refusal of a road ends the session. While a
    /// link carries it, better roads are probed, and the session moves to one
    /// that answers twice. Each link takes the limits of its own road.
    pub async fn carry<A, N>(
        &self,
        client: Client<BoxedIo>,
        app: A,
        mut note: N,
        entropy: &mut (dyn Entropy + Send),
    ) -> Outcome
    where
        A: AsyncRead + AsyncWrite + Unpin + Send,
        N: FnMut(Note),
    {
        self.current.carries(true);
        let connect = |ended: &Ended| {
            let moving = matches!(ended.end, End::Moving);
            async move {
                let same = self.current.on().map(|on| on.at);
                match self.choose().await {
                    Ok((at, link)) if moving && same == Some(at) => Next::SameRelay(link),
                    Ok((_, link)) => Next::Link(link),
                    Err(miss) => Next::Retry(miss.to_string()),
                }
            }
        };
        let heard = |step: Note| {
            self.heard(&step);
            note(step);
        };
        let (offers, probes) = mpsc::channel(1);
        let (roads, current) = (self.roads.clone(), self.current.clone());
        let of_road = move |given: Settings| match current.on() {
            Some(on) => roads[on.at].road.limits().settings(given),
            None => given,
        };
        let farewell = crate::Farewell::of(&client);
        let notices = self
            .roads
            .iter()
            .filter(|e| self.sealed || !e.road.facts().sealed_only)
            .map(|e| e.budget.as_ref().map(|b| b.data.notice()))
            .collect::<Option<Vec<_>>>();
        let exhausted = Box::pin(async move {
            if let Some(notices) = notices.filter(|n| !n.is_empty()) {
                for notice in notices {
                    notice.await;
                }
            } else {
                std::future::pending().await
            }
        });
        let roads = Roads { exhausted, offers: probes, settings: Box::new(of_road) };
        // On the heap: the layer's future is larger than a small thread's
        // stack in a debug build.
        let layer = Box::pin(run_with_offers(client, app, connect, heard, entropy, Some(roads)));
        let mut outcome = tokio::select! {
            biased;
            outcome = layer => outcome,
            never = self.probe(offers) => match never {},
        };
        self.current.carries(false);
        if let Outcome::Layer(Ended { end: End::GaveUp(why), sent, .. }) = &mut outcome
            && let GiveUp::ByteLimit { delivered, .. } = why.cause
            && let Some(farewell) = farewell
        {
            let answer = self.close_at_limit(&farewell, delivered).await;
            why.delivery(*sent, answer);
            return outcome;
        }
        if let Some(on) = self.current.on() {
            let _ = timeout(SETTLE, self.roads[on.at].road.settle()).await;
        }
        outcome
    }

    /// What a step of the session says of the road that it runs on.
    fn heard(&self, step: &Note) {
        let Some(on) = self.current.on() else { return };
        let entry = &self.roads[on.at];
        match step {
            Note::Lost { why } => {
                entry.lost(on.since);
                entry.observe(Err(&Miss::Again(Cause::Away, why.clone())), None);
                self.current.carries(false);
            }
            // The road greeted, and the session did not come up on it. A
            // race that brought no link left the road of before, once lost.
            Note::Retry { .. } if !on.carries && entry.health().state == crate::State::Up => entry.lost(on.since),
            Note::Resumed { .. } | Note::Moved { .. } => self.current.carries(true),
            _ => {}
        }
    }
}
