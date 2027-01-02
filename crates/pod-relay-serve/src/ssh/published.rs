//! A published name's connection on the reverse road (podssh T-649): the
//! TLS listener found a name of the table (`pod_relay_core::ssh::published`)
//! in a connection's ClientHello ([`peek`]), and the connection, each byte
//! untouched from its first, is one session of that pair's node. The road is
//! the session's operator in its own process: a pipe whose far end the
//! operator's leg carries as it carries an operator's socket, so that the
//! node hears `open`, its `ready` comes before any byte, and each byte after
//! it keeps the order and the bounds of an operator's leg, one code for both.
//! The node's own TLS ends the visitor's; the road reads the name, which
//! routed it, and never a byte of the session, which it only carries.

use std::sync::Arc;
use std::time::Duration;

use pod_core::names::check_node_name;
use pod_core::text::one_line;
use pod_relay::reverse::control::{self, NodeOutbound};
use pod_relay_core::ssh::published::{Published, Routed};
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::sni::{self, Read};
use pod_ws::client::WRITE_TIMEOUT;
use pod_ws::close::close_code_and_reason;
use pod_ws::frame;
use pod_ws::session::{Message, RelaySession};
use pod_ws::{Reads, SessionError};
use tokio::io::AsyncWriteExt as _;
use tokio::net::TcpStream;
use tokio::sync::mpsc::Receiver;
use tokio::time::Instant;

use super::reverse::outbox::frames_of;
use super::reverse::{OPEN_WAIT, operator};
use super::{Ssh, now_ms};

/// How long a peek that saw a part waits before it looks again: the bytes
/// stay in the socket, so a peek at once would see the same.
const PEEK_AGAIN: Duration = Duration::from_millis(20);
/// Each direction of the pipe of the session's leg.
const LEG_PIPE: usize = 256 * 1024;
/// The most bytes of the visitor in one frame to the node: under the
/// operator's cap of a frame, 64 KiB.
const CHUNK: usize = 16 * 1024;

/// How long the node's frames that came before a failed send may take to go to
/// the visitor.
const LAST_FRAMES: Duration = Duration::from_millis(500);
/// The node's answer to the session's `open`: the contract's wait for a
/// `ready`, after which the leg closes `1013` itself, and a margin.
const ANSWER_WAIT: Duration = Duration::from_secs(OPEN_WAIT.as_secs() + 5);

/// The table of `rows`, each `NAME=PAIR`, with the name of each pair checked
/// as the reverse road checks one.
pub fn table<S: AsRef<str>>(rows: &[S]) -> Result<Published, String> {
    Published::of(rows, |pair| check_node_name(pair).map_err(|why| why.to_string()))
}

/// Where the ClientHello at the start of `tcp` goes: the node of its name's
/// pair in `table`, or none for each other start, the road's own path. The
/// bytes are peeked, never taken, within the table's wait: a hello that has
/// not come whole by then is none, and the listener's TLS reads what came.
pub async fn peek(table: &Published, tcp: &TcpStream) -> Option<Routed> {
    if table.is_empty() {
        return None;
    }
    let deadline = Instant::now() + table.wait();
    let mut buf = vec![0u8; sni::MOST];
    let look = async {
        loop {
            let n = match tcp.peek(&mut buf).await {
                Ok(n) if n > 0 => n,
                // Its end, or an error: no hello comes.
                _ => return None,
            };
            match sni::read(&buf[..n]) {
                Read::More => tokio::time::sleep(PEEK_AGAIN).await,
                Read::Not => return None,
                Read::Hello(hello) => return table.routed(&hello),
            }
        }
    };
    tokio::time::timeout_at(deadline, look).await.ok().flatten()
}

/// Carry `visitor`, whose ClientHello `routed` names, to the node of its
/// pair, until either side ended; a line at its start and its end names the
/// visitor's address and the name, never a byte.
pub async fn carry(mut visitor: TcpStream, routed: Routed, ssh: Arc<Ssh>) {
    let from = visitor.peer_addr().map(|at| at.ip().to_canonical().to_string()).unwrap_or_else(|_| "a visitor".into());
    let shown = match routed.acme {
        true => format!("a CA's validation of {}", routed.name),
        false => routed.name.clone(),
    };
    // A pair that ended, or none of that name: no TLS of the road's answers
    // for a name that it publishes, so the connection closes.
    let now = now_ms();
    let pair = ssh.pairs.named(&routed.pair).filter(|pair| !pair.lock().ended && pair.expires_ms() > now);
    let Some(pair) = pair.filter(|_| !ssh.pairs.stopping()) else {
        let why = format!("its pair {} is not one of this relay's, or ended, or the relay stops", routed.pair);
        return ssh.event(&format!("publish {shown} from {from}: {why}; the connection closes"));
    };
    // A TLS record goes on at once, as the visitor's own socket sends it.
    let _ = visitor.set_nodelay(true);
    let (near, far) = tokio::io::duplex(LEG_PIPE);
    let of = Of::client(visitor.peer_addr().ok().map(|at| at.ip().to_canonical())).with_pair(&pair.name);
    let session = Arc::new(super::reverse::outbox::session(far, Vec::new()));
    tokio::spawn(operator::leg_of(session, pair, ssh.clone(), of));
    let leg = Arc::new(RelaySession::new(near, Vec::new(), None, WRITE_TIMEOUT).naming("a published name's leg"));
    let (mut frames, reader) = frames_of(leg.clone());
    let started = Instant::now();
    match tokio::time::timeout(ANSWER_WAIT, answered(&mut frames)).await {
        Ok(Ok(())) => ssh.event(&format!("publish {shown} from {from}: to the node of {}", routed.pair)),
        Ok(Err(why)) => {
            reader.abort();
            return ssh.event(&format!("publish {shown} from {from}: {why}; the connection closes"));
        }
        Err(_) => {
            reader.abort();
            let _ = leg.send_close(1000, "").await;
            let why = format!("the node did not answer within {} s", ANSWER_WAIT.as_secs());
            return ssh.event(&format!("publish {shown} from {from}: {why}; the connection closes"));
        }
    }
    let (up, down, why) = pump(&mut visitor, &leg, &mut frames, ssh.limits.half_closed).await;
    reader.abort();
    let _ = leg.send_close(1000, "").await;
    let _ = visitor.shutdown().await;
    let secs = started.elapsed().as_secs();
    ssh.event(&format!("publish {shown} from {from} ended after {secs} s, {up} bytes up and {down} down: {why}"));
}

/// The node's answer to the session's `open`: `Ok` at its `ready`, which
/// the leg sends before any byte of the session; else the words of the
/// node's refusal, or of the leg's end.
async fn answered(frames: &mut Receiver<Result<Message, SessionError>>) -> Result<(), String> {
    loop {
        match frames.recv().await {
            Some(Ok(f)) if f.opcode == frame::OPCODE_TEXT => match control::parse_operator_control(&f.body) {
                Ok(NodeOutbound::Ready { .. }) => return Ok(()),
                Ok(NodeOutbound::Reject { reason, .. }) => {
                    return Err(format!("the node refused it: {}", one_line(&reason)));
                }
                Ok(NodeOutbound::Close { .. }) => return Err("the node closed it".into()),
                // Not a frame of the contract's: the Close that follows says why.
                Err(_) => {}
            },
            Some(Ok(f)) if f.opcode == frame::OPCODE_CLOSE => return Err(closed(&f.body)),
            Some(Ok(_)) => {}
            _ => return Err("its leg ended".into()),
        }
    }
}

/// The words of the leg's Close: `node unavailable`, a halt of the pair's
/// owner, or the contract's other rows.
fn closed(payload: &[u8]) -> String {
    let (code, reason) = close_code_and_reason(payload);
    format!("the relay closed it ({} {})", code.unwrap_or(1005), one_line(&reason))
}

/// Copy both ways between `visitor` and the session's `leg` until one side
/// ended: the visitor's bytes up as binary frames, the node's down as they
/// came. After the visitor's end of its input, the node's bytes still go to
/// it until the node ends the session or is silent for `half_closed`, as
/// the forward road keeps a target's. The bytes each way, and why it ended.
async fn pump(
    visitor: &mut TcpStream,
    leg: &RelaySession<tokio::io::DuplexStream>,
    frames: &mut Receiver<Result<Message, SessionError>>,
    half_closed: Duration,
) -> (u64, u64, String) {
    let (mut from, mut to) = visitor.split();
    let mut reads = Reads::new(leg.pool().clone(), CHUNK);
    let (mut up, mut down) = (0u64, 0u64);
    // Since when the node was silent, once the visitor's input ended.
    let mut quiet: Option<Instant> = None;
    // Until when the frames that came before a failed send are taken.
    let mut lost: Option<Instant> = None;
    let why = loop {
        let silence = quiet.map(|since| since + half_closed);
        tokio::select! {
            read = reads.next(&mut from), if quiet.is_none() && lost.is_none() => match read {
                Ok(bytes) if !bytes.is_empty() => {
                    let n = bytes.len() as u64;
                    match leg.send_body(bytes).await {
                        Ok(()) => up += n,
                        Err(_) => lost = Some(Instant::now() + LAST_FRAMES),
                    }
                }
                // The visitor's input ended: the node may still answer.
                _ => quiet = Some(Instant::now()),
            },
            got = frames.recv() => match got {
                Some(Ok(f)) if f.opcode == frame::OPCODE_BINARY => {
                    if to.write_all(&f.body).await.is_err() {
                        break "the visitor went away".to_string();
                    }
                    down += f.body.len() as u64;
                    if quiet.is_some() {
                        quiet = Some(Instant::now());
                    }
                }
                Some(Ok(f)) if f.opcode == frame::OPCODE_CLOSE => break closed(&f.body),
                // A `reject` or a `close` of the node: its Close follows.
                Some(Ok(_)) => {}
                _ => break "its leg ended".to_string(),
            },
            () = sleep_until(lost), if lost.is_some() => break "its leg ended".to_string(),
            () = sleep_until(silence), if silence.is_some() => {
                break format!("the visitor's input ended, and the node was silent {} s", half_closed.as_secs());
            }
        }
    };
    (up, down, why)
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;

    use super::*;

    /// The node's last bytes, then its Close, while the visitor still sends:
    /// a send fails, and the visitor has each byte and the Close's words.
    #[tokio::test]
    async fn a_visitor_gets_the_node_s_last_bytes_of_a_leg_whose_sends_fail() {
        pod_testkit::need_loopback!();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        for round in 0..50u8 {
            let mut user = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
            let (mut visitor, _) = listener.accept().await.unwrap();
            let (leg, mut far) = tokio::io::duplex(1 << 20);
            let leg = Arc::new(RelaySession::new(leg, Vec::new(), None, LAST_FRAMES));
            user.write_all(&[1; 100]).await.unwrap();
            visitor.readable().await.unwrap();
            let sent = |opcode, payload: &[u8]| {
                let frame = frame::Frame { fin: true, opcode, payload: payload.to_vec() };
                frame::encode(&frame, frame::Role::Server, [0; 4])
            };
            for n in 0..20 {
                far.write_all(&sent(frame::OPCODE_BINARY, &[n; 1000])).await.unwrap();
            }
            far.write_all(&sent(frame::OPCODE_CLOSE, &1000u16.to_be_bytes())).await.unwrap();
            drop(far);
            let (mut frames, _reader) = frames_of(leg.clone());
            let (_, down, why) = pump(&mut visitor, &leg, &mut frames, LAST_FRAMES).await;
            assert_eq!(down, 20_000, "round {round}: {why}");
            assert_ne!(why, "its leg ended", "round {round}: the node's Close says why");
            drop(visitor);
            let mut came = Vec::new();
            let _ = user.read_to_end(&mut came).await;
            assert_eq!(came.len(), 20_000, "round {round}");
        }
    }
}
