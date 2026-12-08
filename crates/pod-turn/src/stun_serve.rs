//! The STUN responder on a UDP socket that the caller bound (feature
//! `stun-serve`): each Binding request that [`super::Limit`] allows gets
//! [`super::answer`]; each other datagram gets nothing.

use std::convert::Infallible;

use tokio::net::UdpSocket;
use tokio::time::Instant;

use super::{Limit, Rates, answer};

/// The largest datagram read: a Binding request is 20 bytes and a few
/// attributes, and a datagram cut at this size is no request.
const DATAGRAM: usize = 1500;

/// Answer each Binding request on `socket` under `rates`, until the task
/// ends. The clock is tokio's, so a paused runtime of a test drives it.
pub async fn serve(socket: UdpSocket, rates: Rates) -> Infallible {
    let origin = Instant::now();
    let mut limit = Limit::new(rates, origin.elapsed());
    let mut buffer = vec![0u8; DATAGRAM];
    loop {
        // An error of one datagram (an ICMP of an earlier answer) ends
        // nothing: the next one is read.
        let Ok((n, from)) = socket.recv_from(&mut buffer).await else { continue };
        let Some(reply) = answer(&buffer[..n], from) else { continue };
        if limit.allow(from.ip(), origin.elapsed()) {
            let _ = socket.send_to(&reply, from).await;
        }
    }
}
