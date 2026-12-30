//! The carry of a session over the channel, which a handover can hold. Each
//! direction stops between two messages: the one out after a
//! whole message, never inside one, and the one in after it wrote each
//! message that came whole, keeping the bytes of one cut short. So the next
//! binary takes the channel at the same nonces, and the peer, which never
//! knew, goes on. The bytes in come into a buffer of their own, not a read
//! of one frame, as a read that a hold cut would lose what it had read.

use std::time::Duration;

use snow::StatelessTransportState;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};

use super::stall::{Waits, Way};
use super::{Channel, seal_into};
use crate::frame::{DATA, END, LENGTH, NET};
use crate::hold::{Hold, held};
use crate::{Error, MAX_DATA, TAG};

/// The most bytes read from the peer at once.
const CHUNK: usize = 64 * 1024;
/// The bytes of a read that waits with nothing before it, and how long the
/// larger buffers wait for the next byte: an idle session holds none.
const FIRST_READ: usize = 4 * 1024;
const REST: Duration = Duration::from_secs(1);

/// Where a carry starts: at the session's start, or where a handover held
/// it in the binary before this one.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Start {
    /// This end's `END` went out: its application's bytes are over.
    pub out_ended: bool,
    /// The peer's `END` came, and the application's write side is shut.
    pub in_ended: bool,
    /// Bytes from the peer that no whole message took yet.
    pub unread: Vec<u8>,
    /// Bytes of this end's messages, sealed in the binary before this one,
    /// that the stream under the channel had not taken: they go first.
    pub to_layer: Vec<u8>,
}

/// How a carry ended.
pub enum Carried<T, A> {
    /// Both directions ended.
    Ended,
    /// A handover held it between messages.
    Held(Held<T, A>),
}

/// A carry that a handover held: the stream and the application, as they
/// were, the nonces of the next message each way, where each direction
/// stands, the keys, and whether the net's documents ride.
pub struct Held<T, A> {
    pub transport: T,
    pub app: A,
    pub sent: u64,
    pub received: u64,
    pub start: Start,
    pub keys: Option<zeroize::Zeroizing<[u8; 64]>>,
    pub net: Option<pod_identity::PublicKey>,
}

/// The message of the first whole frame of `buf`; `None` while it is cut short.
/// An empty frame is none that the channel has.
fn first_message(buf: &[u8]) -> Result<Option<&[u8]>, Error> {
    let Some((len, rest)) = buf.split_first_chunk::<LENGTH>() else { return Ok(None) };
    match usize::from(u16::from_be_bytes(*len)) {
        0 => Err(Error::Malformed("an empty frame".into())),
        len => Ok(rest.get(..len)),
    }
}

/// [`first_message`], taken out of `buf`.
#[cfg(any(test, feature = "fuzzing"))]
pub(crate) fn take_frame(buf: &mut Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
    let Some(message) = first_message(buf)?.map(<[u8]>::to_vec) else { return Ok(None) };
    buf.drain(..LENGTH + message.len());
    Ok(Some(message))
}

/// Check and decrypt one message with the next nonce in: its type and its
/// length in `plain`, type byte included.
fn open(
    state: &StatelessTransportState,
    nonce: &mut u64,
    cipher: &[u8],
    plain: &mut [u8],
) -> Result<(u8, usize), Error> {
    if cipher.len() <= TAG {
        return Err(Error::Malformed("a message no longer than its tag".into()));
    }
    // A failed check is all that the channel knows: the relay can have
    // changed, dropped, repeated or moved the message. No part of it is used.
    let n = state.read_message(*nonce, cipher, plain).map_err(|_| Error::Tampered)?;
    *nonce += 1;
    if n == 0 {
        return Err(Error::Malformed("a message with no type".into()));
    }
    Ok((plain[0], n))
}

/// The end of `read`, or `None` after `wait`; with no `wait`, no timer.
async fn within<F: Future>(wait: Option<Duration>, read: F) -> Option<F::Output> {
    match wait {
        Some(wait) => tokio::time::timeout(wait, read).await.ok(),
        None => Some(read.await),
    }
}

/// The error of a failed read of the application, or a failed write to it:
/// at a node the application is the target, not the stream under the
/// channel.
fn of_app(at_node: bool) -> impl Fn(std::io::Error) -> Error + Copy {
    move |e| if at_node { Error::Target(e) } else { Error::Io(e) }
}

/// The direction out: whether it ended, or a hold stopped it. `first` are
/// whole messages sealed before, which go out before any new one.
async fn outbound<T, A>(
    (state, sent): (&StatelessTransportState, &mut u64),
    (from_app, app_failed): (&mut ReadHalf<A>, impl Fn(std::io::Error) -> Error + Copy),
    to_peer: &mut WriteHalf<T>,
    hold: Option<&Hold>,
    waits: &Waits,
    (ended, first, chunk): (bool, Vec<u8>, usize),
) -> Result<bool, Error>
where
    T: AsyncWrite,
    A: AsyncRead,
{
    if !first.is_empty() {
        waits.write(Way::Out, to_peer, &first, 0).await.map_err(Error::Io)?;
    }
    if ended {
        return Ok(true);
    }
    // The type of a message, then the bytes that one read gives; and the frame of
    // the sealed message. Both serve each message, and go after a rest.
    let most = chunk.clamp(1, MAX_DATA);
    let mut plain = vec![DATA; 1 + most.min(FIRST_READ)];
    let mut frame = Vec::new();
    loop {
        let wait = (plain.len() > 1 + FIRST_READ).then_some(REST);
        // A read that the hold cuts took nothing: a read is the one await
        // that a hold ends, and a message, once read, goes out whole.
        let read = tokio::select! {
            biased;
            () = held(hold) => return Ok(false),
            read = within(wait, from_app.read(&mut plain[1..])) => read,
        };
        let Some(read) = read else {
            (plain, frame) = (vec![DATA; 1 + FIRST_READ], Vec::new());
            continue;
        };
        let n = read.map_err(app_failed)?;
        if n == 0 {
            // The stream stays open: the peer's bytes can still come.
            let n = seal_into(state, sent, &[END], &mut frame)?;
            waits.write(Way::Out, to_peer, &frame[..n], 0).await.map_err(Error::Io)?;
            return Ok(true);
        }
        waits.read(Way::Out, n);
        let sealed = seal_into(state, sent, &plain[..1 + n], &mut frame)?;
        waits.write(Way::Out, to_peer, &frame[..sealed], 0).await.map_err(Error::Io)?;
        if n == FIRST_READ && n < most {
            plain.resize(1 + most, DATA);
        }
    }
}

impl<T: AsyncRead + AsyncWrite + Unpin> Channel<T> {
    /// [`Channel::carry`], from `start`, until both directions end or `hold`
    /// is asked: then each direction stops at its next boundary, and the
    /// carry gives back what the next binary takes.
    pub async fn carry_held<A>(self, app: A, hold: Option<&Hold>, start: Start) -> Result<Carried<T, A>, Error>
    where
        A: AsyncRead + AsyncWrite + Unpin,
    {
        let Channel { transport, state, mut sent, mut received, net, keys, events, at_node, chunk, .. } = self;
        let app_failed = of_app(at_node);
        let waits = &Waits::new(events);
        let peer = net.as_ref().map(|(_, peer)| *peer);
        let (mut from_peer, mut to_peer) = tokio::io::split(transport);
        let (mut from_app, mut to_app) = tokio::io::split(app);
        let Start { out_ended, in_ended, unread, to_layer } = start;
        let state = &state;
        let from = (&mut from_app, app_failed);
        let out = outbound((state, &mut sent), from, &mut to_peer, hold, waits, (out_ended, to_layer, chunk));
        let inbound = async {
            let mut buf = unread;
            if in_ended {
                return Ok((true, buf));
            }
            // The messages before `at` were taken. Both buffers serve each
            // message, and go after a rest.
            let (mut at, mut plain) = (0, Vec::new());
            loop {
                while let Some(message) = first_message(&buf[at..])? {
                    if plain.len() < message.len() {
                        plain.resize(message.len(), 0);
                    }
                    let opened = open(state, &mut received, message, &mut plain)?;
                    at += LENGTH + message.len();
                    match opened {
                        (DATA, n) => {
                            let left = buf.len() - at;
                            waits.write(Way::In, &mut to_app, &plain[1..n], left).await.map_err(app_failed)?;
                        }
                        (END, _) => {
                            let _ = to_app.shutdown().await;
                            buf.drain(..at);
                            return Ok((true, buf));
                        }
                        // The binary says what it did with the document; the
                        // session goes on either way.
                        (NET, n) if net.is_some() => {
                            if let Some((docs, peer)) = &net {
                                let _ = docs.take(peer, &plain[1..n]);
                            }
                        }
                        (kind, _) => return Err(Error::Malformed(format!("a message of type {kind} in a session"))),
                    }
                }
                buf.drain(..std::mem::take(&mut at));
                let awake = !plain.is_empty();
                buf.reserve(if plain.len() >= FIRST_READ { CHUNK } else { FIRST_READ });
                let n = tokio::select! {
                    biased;
                    () = held(hold) => return Ok((false, buf)),
                    () = tokio::time::sleep(REST), if awake && buf.is_empty() => {
                        (buf, plain) = (Vec::new(), Vec::new());
                        continue;
                    }
                    read = from_peer.read_buf(&mut buf) => read.map_err(Error::Io)?,
                };
                // An end where a frame would start, or inside one: a cut.
                if n == 0 {
                    return Err(Error::Cut);
                }
                waits.read(Way::In, n);
            }
        };
        let (out_done, (in_done, unread)) = tokio::try_join!(out, inbound)?;
        let (mut transport, app) = (from_peer.unsplit(to_peer), from_app.unsplit(to_app));
        if out_done && in_done {
            let _ = transport.shutdown().await;
            return Ok(Carried::Ended);
        }
        let start = Start { out_ended: out_done, in_ended: in_done, unread, to_layer: Vec::new() };
        Ok(Carried::Held(Held { transport, app, sent, received, start, keys, net: peer }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_taken_whole_or_waits() {
        let mut buf = vec![0, 3, 1, 2];
        assert_eq!(take_frame(&mut buf).unwrap(), None, "cut short");
        assert_eq!(buf, vec![0, 3, 1, 2], "nothing taken");
        buf.extend_from_slice(&[3, 0, 1]);
        assert_eq!(take_frame(&mut buf).unwrap(), Some(vec![1, 2, 3]));
        assert_eq!(buf, vec![0, 1], "the next frame's start stays");
        let mut empty = vec![0, 0, 9];
        assert!(matches!(take_frame(&mut empty), Err(Error::Malformed(_))));
    }
}
