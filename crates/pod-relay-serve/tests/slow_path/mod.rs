//! A way to a relay on the loopback that has the delay and the speed of a
//! network, for the measures of the reverse road.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

/// One direction of a way: each piece goes to `to` once `delay` passed since
/// it came, or since the ones before it went at `mbit`. The way never waits
/// with a read, as a network does not.
async fn later(mut from: impl AsyncRead + Unpin, mut to: impl AsyncWrite + Unpin, delay: Duration, mbit: Option<u64>) {
    let (due, mut pieces) = mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    let take = async move {
        let mut busy = tokio::time::Instant::now();
        loop {
            let mut piece = Vec::with_capacity(64 * 1024);
            let read = from.read_buf(&mut piece).await.unwrap_or(0);
            let takes = mbit.map_or(0, |mbit| read as u64 * 8 / mbit);
            busy = busy.max(tokio::time::Instant::now()) + Duration::from_micros(takes);
            if read == 0 || due.send((busy + delay, piece)).is_err() {
                return;
            }
        }
    };
    let give = async move {
        while let Some((at, piece)) = pieces.recv().await {
            tokio::time::sleep_until(at).await;
            if to.write_all(&piece).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    };
    tokio::join!(take, give);
}

/// The port of a way to the relay at `to`, with `delay` and `mbit` each way.
pub async fn way(to: u16, delay: Duration, mbit: Option<u64>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().expect("its address").port();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let Ok(relay) = TcpStream::connect(("127.0.0.1", to)).await else { return };
            let _ = (client.set_nodelay(true), relay.set_nodelay(true));
            let ((from_client, to_client), (from_relay, to_relay)) = (client.into_split(), relay.into_split());
            tokio::spawn(later(from_client, to_relay, delay, mbit));
            tokio::spawn(later(from_relay, to_client, delay, mbit));
        }
    });
    port
}
