//! The binary messages of a WebSocket session of `pod-ws`, as iroh-relay's
//! server takes a WebSocket: a stream of them and a sink of them. A task of
//! each way moves them through a queue, as the session is read and written
//! by `&self` from two tasks. At a planned stop ([`Stop`]), the session
//! closes with `1012 relay restarting`, and the stop waits for the client's
//! answer.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use futures_channel::mpsc;
use iroh_relay::ExportKeyingMaterial;
use iroh_relay::protos::streams::StreamError;
use n0_error::AnyError;
use n0_future::{Sink, Stream, StreamExt};
use pod_core::stop::Stop;
use pod_relay_core::stop::{CODE as RESTART_CODE, REASON as RESTART_REASON};
use pod_ws::RelaySession;
use pod_ws::frame::{OPCODE_BINARY, OPCODE_CLOSE};
use tokio::io::{AsyncRead, AsyncWrite};

/// The messages that wait each way between the session and iroh-relay.
const QUEUE: usize = 64;
/// How long a session waits for its client's answer to the close of a
/// planned stop: the whole wait of the stop.
const STOP_WAIT: std::time::Duration = std::time::Duration::from_millis(pod_relay_core::stop::WAIT_MS);

/// The messages of one client's session.
pub struct Frames {
    from: mpsc::Receiver<Bytes>,
    to: mpsc::Sender<Bytes>,
}

/// [`Frames`] over `session`: its end, either way, ends both, and so does a
/// planned stop of `stop`, which counts the session until its read ends.
pub fn bridge<S>(session: Arc<RelaySession<S>>, stop: &Stop) -> Frames
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut came, from) = mpsc::channel::<Bytes>(QUEUE);
    let (to, mut going) = mpsc::channel::<Bytes>(QUEUE);
    let reader = session.clone();
    let (mut counted, mut told) = (stop.socket(), stop.socket());
    tokio::spawn(async move {
        use n0_future::SinkExt;
        // A client that does not answer the close of a stop ends its
        // session after the stop's wait.
        let answer_due = async {
            counted.stopped().await;
            tokio::time::sleep(STOP_WAIT).await;
        };
        tokio::pin!(answer_due);
        loop {
            let read = tokio::select! {
                read = reader.read_frame() => read,
                () = &mut answer_due => return,
            };
            match read {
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
        loop {
            let message = tokio::select! {
                message = going.next() => message,
                // iroh-relay's server sends no message of a restart: the
                // close of the stop is the word, after the write that runs.
                () = told.stopped() => {
                    let _ = session.send_close(RESTART_CODE, RESTART_REASON).await;
                    return;
                }
            };
            let Some(message) = message else { break };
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
