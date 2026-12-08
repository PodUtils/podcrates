//! The binary messages of a WebSocket session of `pod-ws`, as iroh-relay's
//! server takes a WebSocket: a stream of them and a sink of them. A task of
//! each way moves them through a queue, as the session is read and written
//! by `&self` from two tasks.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use futures_channel::mpsc;
use iroh_relay::ExportKeyingMaterial;
use iroh_relay::protos::streams::StreamError;
use n0_error::AnyError;
use n0_future::{Sink, Stream, StreamExt};
use pod_ws::RelaySession;
use pod_ws::frame::{OPCODE_BINARY, OPCODE_CLOSE};
use tokio::io::{AsyncRead, AsyncWrite};

/// The messages that wait each way between the session and iroh-relay.
const QUEUE: usize = 64;

/// The messages of one client's session.
pub struct Frames {
    from: mpsc::Receiver<Bytes>,
    to: mpsc::Sender<Bytes>,
}

/// [`Frames`] over `session`: its end, either way, ends both.
pub fn bridge<S>(session: Arc<RelaySession<S>>) -> Frames
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut came, from) = mpsc::channel::<Bytes>(QUEUE);
    let (to, mut going) = mpsc::channel::<Bytes>(QUEUE);
    let reader = session.clone();
    tokio::spawn(async move {
        use n0_future::SinkExt;
        loop {
            match reader.read_frame().await {
                Ok(message) if message.opcode == OPCODE_BINARY => {
                    if came.send(Bytes::from(message.payload)).await.is_err() {
                        return;
                    }
                }
                // The session echoed a Close; the end of `came` ends
                // iroh-relay's client.
                Ok(message) if message.opcode == OPCODE_CLOSE => return,
                // The protocol has no text: one is skipped, as iroh's server
                // skips it.
                Ok(_) => {}
                Err(_) => return,
            }
        }
    });
    tokio::spawn(async move {
        while let Some(message) = going.next().await {
            if session.send_binary(&message).await.is_err() {
                return;
            }
        }
        // iroh-relay let go of its client: the session ends with it.
        let _ = session.send_close(1000, "").await;
    });
    Frames { from, to }
}

/// A queue whose other end is gone: the session ended.
fn gone(_: mpsc::SendError) -> StreamError {
    AnyError::from_string("the relay's session with this client ended".into())
}

impl Stream for Frames {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Stream::poll_next(Pin::new(&mut self.from), cx).map(|message| message.map(Ok))
    }
}

impl Sink<Bytes> for Frames {
    type Error = StreamError;

    fn poll_ready(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), StreamError>> {
        Sink::poll_ready(Pin::new(&mut self.to), cx).map_err(gone)
    }

    fn start_send(mut self: Pin<&mut Self>, message: Bytes) -> Result<(), StreamError> {
        Sink::start_send(Pin::new(&mut self.to), message).map_err(gone)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), StreamError>> {
        Sink::poll_flush(Pin::new(&mut self.to), cx).map_err(gone)
    }

    fn poll_close(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), StreamError>> {
        Sink::poll_close(Pin::new(&mut self.to), cx).map_err(gone)
    }
}

/// None: the caller's TLS is not reachable from the session, so a client's
/// header of keying material never matches, and the challenge is asked.
impl ExportKeyingMaterial for Frames {
    fn export_keying_material<T: AsMut<[u8]>>(&self, _: T, _: &[u8], _: Option<&[u8]>) -> Option<T> {
        None
    }
}
