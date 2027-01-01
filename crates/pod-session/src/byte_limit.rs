//! End a session after its last road reaches its byte limit. A fresh link
//! proves the session secret, then each side gives its final delivery offset.
//!
//! In [`GiveUp::ByteLimit`], `delivered` counts the bytes written to the
//! application of this side, and `peer_delivered` those written to the other
//! one: `None` without a valid final ACK. `Ended::sent` counts the bytes read
//! from the application.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

use crate::client::{self, Greeted};
use crate::decode::Decoder;
use crate::record::Record;
use crate::{Ask, Carry, End, Ended, GaveUp, GiveUp, OsEntropy, Secret, SessionId, Settings};

/// Bytes after the greeting in the close exchange. The featureless OPEN,
/// PROOF, ACCEPT and two ACK records fit in 256 bytes.
pub const CLOSE_BYTES: u64 = 256;

/// This offset is reserved for a close in the authenticated resume handshake.
pub(crate) const OFFSET: u64 = u64::MAX - 1;

impl Carry {
    pub(crate) fn byte_limit(&self) -> End {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let held = self.undelivered();
        let delivered = state.received() - held as u64;
        let reason = format!(
            "Session byte limit reached. {delivered} received bytes delivered, {held} not delivered. {} of {} sent bytes acknowledged.",
            state.acknowledged(),
            state.sent()
        );
        End::GaveUp(GaveUp { cause: GiveUp::ByteLimit { delivered, peer_delivered: None }, reason })
    }
}

async fn acknowledgement(link: &mut (impl AsyncRead + Unpin), decoder: &mut Decoder) -> Option<u64> {
    let mut buf = [0; 64];
    loop {
        if let Some(record) = decoder.next().ok()? {
            return match record {
                Record::Ack { offset } => Some(offset),
                _ => None,
            };
        }
        let n = link.read(&mut buf).await.ok()?;
        if n == 0 {
            return None;
        }
        decoder.push(&buf[..n]);
    }
}

/// Close the session and get the number of bytes delivered to the target.
/// The caller bounds the time and the bytes for this exchange.
pub async fn close<L>(link: Greeted<L>, id: SessionId, secret: &Secret, delivered: u64) -> Option<u64>
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    if !link.layer() {
        return None;
    }
    let ask = Ask::Resume { id, secret: Secret::from_bytes(*secret.bytes()), received: OFFSET };
    let mut parts =
        link.start(ask, Settings { features: &[], ..Settings::default() }, &mut OsEntropy).await.ok()?.into_parts();
    let (mut decoder, _) = parts.layer?;
    client::send(&mut parts.link, &Record::Ack { offset: delivered }).await.ok()?;
    acknowledgement(&mut parts.link, &mut decoder).await
}

pub(crate) async fn answer<L: AsyncRead + AsyncWrite + Unpin>(
    mut link: L,
    mut decoder: Decoder,
    carry: Carry,
    tell: &crate::budget::Tell,
) -> Ended {
    let (sent, received) = {
        let state = carry.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.sent(), state.received())
    };
    let delivered = received - carry.undelivered() as u64;
    let mut end = carry.byte_limit();
    drop(carry);
    let until = tokio::time::Instant::now() + Duration::from_secs(1);
    let peer = tokio::time::timeout_at(until, acknowledgement(&mut link, &mut decoder)).await.ok().flatten();
    if let End::GaveUp(why) = &mut end {
        why.delivery(sent, peer);
        tell.say("session.byte_limit", &why.reason);
    }
    let _ = tokio::time::timeout_at(until, client::send(&mut link, &Record::Ack { offset: delivered })).await;
    Ended { end, sent, received }
}

impl GaveUp {
    /// Add the final count from the peer, if its answer arrived.
    pub fn delivery(&mut self, sent: u64, delivered: Option<u64>) {
        let GiveUp::ByteLimit { peer_delivered, .. } = &mut self.cause else { return };
        *peer_delivered = delivered.filter(|n| *n <= sent);
        match *peer_delivered {
            Some(n) => self.reason.push_str(&format!(" {} sent bytes not delivered.", sent - n)),
            None => self.reason.push_str(" Final delivery unconfirmed."),
        }
    }
}
