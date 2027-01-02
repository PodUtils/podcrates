//! The end of an operator's socket whose send failed: what the relay sent
//! before that is still there to read.

use std::time::Duration;

use pod_ws::SessionError;
use pod_ws::frame;
use pod_ws::session::Message;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

use super::control::{self, NodeOutbound};
use super::operator::Outcome;

/// Why the session of a send that failed ended, with no Close.
pub(super) const BROKE: &str = "the relay connection broke";

/// Write `bytes` to the local side and flush it.
pub(super) async fn write_now<W: AsyncWrite + Unpin>(local: &mut W, bytes: &[u8]) -> std::io::Result<()> {
    local.write_all(bytes).await?;
    local.flush().await
}

/// How long a send that failed waits for what the relay sent before the link
/// ended: the node's last bytes, and a Close that may have crossed the send.
const CLOSE_CROSSED: Duration = Duration::from_millis(500);

/// A send that failed with `why`: the node's bytes that came before the link
/// ended go to the `local` side, where somebody takes them, as the layer's
/// `CLOSE` can be among them. Then the relay's Close, when one came, so that a
/// planned stop (`1012`) is not taken for a lost link; else a link that broke.
pub(super) async fn broken<W: AsyncWrite + Unpin>(
    frames: &mut mpsc::Receiver<Result<Message, SessionError>>,
    mut text_reason: Option<String>,
    mut local: Option<&mut W>,
    closing: bool,
    why: &str,
) -> Outcome {
    let rest = async {
        while let Some(Ok(f)) = frames.recv().await {
            match f.opcode {
                frame::OPCODE_BINARY if !f.body.is_empty() => {
                    if let Some(to) = local.as_mut()
                        && write_now(to, &f.body).await.is_err()
                    {
                        local = None;
                    }
                }
                frame::OPCODE_TEXT => {
                    if let Ok(NodeOutbound::Close { reason: Some(reason), .. }) =
                        control::parse_operator_control(&f.body)
                    {
                        text_reason = Some(reason);
                    }
                }
                frame::OPCODE_CLOSE => return Some(f.body),
                _ => {}
            }
        }
        None
    };
    match tokio::time::timeout(CLOSE_CROSSED, rest).await {
        Ok(Some(close)) => Outcome::from_close(&close, text_reason, closing),
        _ => Outcome::Ended { code: 1006, reason: why.to_string() },
    }
}
