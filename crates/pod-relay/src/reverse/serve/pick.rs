use std::future::Future;

use tokio::sync::mpsc;

use super::super::fair::{Slot, Turn};
use super::super::framing::SessionId;
use super::Out;

/// A session's turn, taken out of its line.
pub(super) type DataTurn = Turn<SessionId, Out>;

/// What the writer sends next: control first, then one session's turn.
/// `None` once both queues closed.
///
/// One poll looks at the two queues in turn. Another thread can queue a
/// `ready`, then the first bytes of its session, between the two looks: the
/// poll then finds the bytes alone, and the writer drops the bytes of a
/// session that is not readied: the client then waits 30 s for the greeting of
/// the resumable layer. So the control queue is looked at again behind each
/// turn, which waits in `held` until that queue is empty.
pub(super) async fn pick<D>(
    control: &mut mpsc::Receiver<Out>,
    held: &mut Option<DataTurn>,
    data: D,
) -> Option<(Out, Option<Slot<SessionId, Out>>)>
where
    D: Future<Output = Option<DataTurn>>,
{
    if let Ok(out) = control.try_recv() {
        return Some((out, None));
    }
    if let Some(turn) = held.take() {
        return Some((turn.piece, Some(turn.slot)));
    }
    let turn = tokio::select! {
        biased;
        Some(out) = control.recv() => return Some((out, None)),
        Some(turn) = data => turn,
        else => return None,
    };
    match control.try_recv() {
        Ok(out) => {
            *held = Some(turn);
            Some((out, None))
        }
        Err(_) => Some((turn.piece, Some(turn.slot))),
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::fair::Fair;
    use super::super::{SESSION_READS, SOCKET_READS};
    use super::*;

    /// A `ready` and the first bytes of its session come between the two
    /// looks of one poll: the `ready` goes first, and the bytes follow it.
    #[tokio::test]
    async fn a_ready_that_comes_between_the_two_looks_goes_before_its_bytes() {
        let id = SessionId::parse(&[b'a'; 32]).unwrap();
        let (tx, mut control) = mpsc::channel(4);
        let data: Fair<SessionId, Out> = Fair::new(SESSION_READS, SOCKET_READS);
        // The second look finds what another thread queued after the first.
        let late = async {
            tx.try_send(Out::Ready(id)).expect("room");
            data.push(id, Out::Data(id, b"greeting".to_vec().into()), 1).await.unwrap();
            data.next().await
        };
        let mut held = None;
        let (first, _) = pick(&mut control, &mut held, late).await.expect("a first piece");
        assert!(matches!(first, Out::Ready(_)), "the bytes went before the ready");
        let (second, room) = pick(&mut control, &mut held, data.next()).await.expect("the bytes");
        assert!(matches!(second, Out::Data(_, bytes) if bytes[..] == b"greeting"[..]));
        assert!(room.is_some() && held.is_none());
        // Both queues closed: the end.
        drop((tx, room));
        data.shut();
        assert!(pick(&mut control, &mut held, data.next()).await.is_none());
    }
}
