//! Each close of the reverse table, one row each, and what podssh does about
//! it. The relay publishes one table, for the reverse path (generated from its
//! `worker/src/reverse.js`, version 2026-10-03-r2); the forward close set is
//! published nowhere, so no row is invented for it. The column "Observed by"
//! is part of each row, and the reason tells apart two rows of one code:
//! `1011 node unavailable` and `1011 node offline` differ in their prose alone.

use pod_relay_core::contract::ssh::REVERSE_CLOSES;

/// How far a close lets a retry go. Retrying `1009 session byte cap` on the
/// same session, or `1001 pair expired` on the same name, is a loop that never
/// ends; so each class is its own decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    /// No retry: the fault is in podssh's own bytes, a credential, or the
    /// relay's policy, and a reconnection gets the same close.
    Never,
    /// The session is over, and the socket is fine: open a new session.
    NewSession,
    /// The pair is over (its 72 hours passed): make a new pair.
    NewPair,
    /// The socket is gone, and the pair and the name are good: reconnect.
    Reconnect,
}

impl Retry {
    pub fn is_retryable(self) -> bool {
        matches!(self, Retry::NewSession | Retry::NewPair | Retry::Reconnect)
    }
}

/// The action that the table's column "Meaning and action" gives, one for each
/// distinct action of its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    /// `1001 operator stopped reverse relay`: `POST /v1/stop/<name>` ran.
    Stop,
    /// `1001 pair expired`: make a new pair.
    MintNewPair,
    /// `1003 unknown session id`: open the session again; never invent an id.
    ReopenSession,
    /// `1003` for control or a prefix: the bytes that podssh sent were wrong.
    FixCodec,
    /// `1003 data before ready`: answer `open` with `ready` first.
    AnswerReadyFirst,
    /// `1003 binary frames required`: the operator sent a text frame.
    DoNotSendText,
    /// `1008 unknown role`: reconnect if it is seen.
    Reconnect,
    /// `1008 wait for ready`: the operator sent data before the node readied.
    WaitForReady,
    /// `1009 control frame byte cap`: a control frame over 4 KiB.
    ShrinkControl,
    /// `1009 bad multiplex frame`: the whole id, in the same frame.
    AlwaysPrefixFullId,
    /// `1009 session byte cap`: one session passed the relay's cap,
    /// both ways together.
    OpenNewSession,
    /// `1009 frame byte cap`: an operator frame over 65536 bytes.
    ChunkTo64K,
    /// `1011 relay backpressure`: over 1 MiB queued, and the frame dropped.
    SlowDown,
    /// `1011 node unavailable`: the `open` could not be queued to the node.
    RetryOpen,
    /// `1011 node offline`: data came with no node connected.
    WaitAndRetry,
    /// `1011 node disconnected`: the node's socket ended with no reason.
    ReconnectNode,
    /// `1011 socket error`: an error of the socket itself.
    ReconnectSocket,
    /// `1013 node open timeout`: no `ready` within 15 s.
    ReadyDeadlineMissed,
    /// `1013 reverse message rate cap`: the optional fuse of a name tripped.
    BackOff,
    /// A node's `close` (1000) or `reject` (1011): read the reason, not the code.
    ParseReasonNotCode,
    /// `1000 session ended`: the answer to a Close of the client.
    NormalEnd,
    /// `1001 node replaced`: a newer socket of the pair's node took the name.
    StandBack,
    /// `1008 not a member of the net`: a new list of the net does not have the
    /// key, or not that of the node; the pair ended.
    LeftNet,
    /// No row matched. Not a default action: there is nothing to be right
    /// about for a close that no table gives.
    Unknown,
}

impl SessionAction {
    pub fn explain(self) -> &'static str {
        match self {
            SessionAction::Stop => "revocation ran; do not retry this name",
            SessionAction::MintNewPair => "the 72h pair TTL elapsed; create a new pair",
            SessionAction::ReopenSession => "the frame named a stale id; re-open the session",
            SessionAction::FixCodec => "this client sent bytes the relay refused; fix the codec",
            SessionAction::AnswerReadyFirst => "answer open with ready before sending data",
            SessionAction::DoNotSendText => "the operator leg is binary-only; never send a text frame",
            SessionAction::Reconnect => "no role attachment; reconnect if seen",
            SessionAction::WaitForReady => "data arrived before ready; wait for it",
            SessionAction::ShrinkControl => "node JSON control exceeded 4 KiB; keep controls small",
            SessionAction::AlwaysPrefixFullId => "the id and the payload must be one frame",
            SessionAction::OpenNewSession => "one session exceeded the relay's cap of bytes; open a new one",
            SessionAction::ChunkTo64K => "one operator frame exceeded 65536; chunk to 64 KiB",
            SessionAction::SlowDown => "over 1 MiB queued and the frame was dropped; slow down",
            SessionAction::RetryOpen => "the open could not be queued; retry opening",
            SessionAction::WaitAndRetry => "no node connected; wait and retry",
            SessionAction::ReconnectNode => "the node socket ended; reconnect the session",
            SessionAction::ReconnectSocket => "transport socket error; reconnect",
            SessionAction::ReadyDeadlineMissed => "no ready within 15 s; answer open faster",
            SessionAction::BackOff => "the per-name rate fuse tripped; back off",
            SessionAction::ParseReasonNotCode => "a node close or reject relayed this; read the reason",
            SessionAction::NormalEnd => "answer to a client-initiated close",
            SessionAction::StandBack => "a newer node of this pair took the name; wait for it, and never replace it",
            SessionAction::LeftNet => {
                "the newest list of the net does not have this key, or not the node's; ask its owner"
            }
            SessionAction::Unknown => "no published row matches this close",
        }
    }
}

/// The socket that a close lands on, as the column "Observed by" gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leg {
    Either,
    /// The node's socket; a close that the relay makes there for cause is
    /// forwarded to the operator's sessions too.
    Node,
    Operator,
}

/// One row of the table, with the action that the row states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseRow {
    pub code: u16,
    /// The column "Reason" as the contract words it; a match ignores the
    /// case. The reason, not the code, tells two rows apart.
    pub reason: &'static str,
    pub observed_by: Leg,
    pub action: SessionAction,
    /// The line of the row in the pinned copy of the contract, which a
    /// message cites; a test reads that line back. 0 for a row that the
    /// pinned copy does not have.
    pub spec_line: u16,
}

/// One row: the code and the reason are those of the entry `$at` of
/// `contract::ssh::REVERSE_CLOSES`, so no copy of them exists here.
macro_rules! row {
    ($at:expr, $leg:expr, $action:expr, $line:expr) => {
        CloseRow {
            code: REVERSE_CLOSES[$at].code,
            reason: REVERSE_CLOSES[$at].reason,
            observed_by: $leg,
            action: $action,
            spec_line: $line,
        }
    };
}

/// The table, in the order of the contract; a test checks each row against
/// its line of the pinned copy.
#[rustfmt::skip]
pub const CLOSE_ROWS: &[CloseRow] = &[
    row!(0, Leg::Either, SessionAction::Stop, 170),
    row!(1, Leg::Either, SessionAction::MintNewPair, 171),
    row!(2, Leg::Node, SessionAction::ReopenSession, 172),
    row!(3, Leg::Node, SessionAction::FixCodec, 173),
    row!(4, Leg::Node, SessionAction::FixCodec, 174),
    row!(5, Leg::Node, SessionAction::FixCodec, 175),
    row!(6, Leg::Node, SessionAction::FixCodec, 176),
    row!(7, Leg::Node, SessionAction::AnswerReadyFirst, 177),
    row!(8, Leg::Operator, SessionAction::DoNotSendText, 178),
    row!(9, Leg::Either, SessionAction::Reconnect, 179),
    row!(10, Leg::Operator, SessionAction::WaitForReady, 180),
    row!(11, Leg::Node, SessionAction::ShrinkControl, 181),
    row!(12, Leg::Node, SessionAction::AlwaysPrefixFullId, 182),
    row!(13, Leg::Operator, SessionAction::OpenNewSession, 183),
    row!(14, Leg::Operator, SessionAction::ChunkTo64K, 184),
    row!(15, Leg::Either, SessionAction::SlowDown, 185),
    row!(16, Leg::Operator, SessionAction::RetryOpen, 186),
    row!(17, Leg::Operator, SessionAction::WaitAndRetry, 187),
    row!(18, Leg::Operator, SessionAction::ReconnectNode, 188),
    row!(19, Leg::Either, SessionAction::ReconnectSocket, 189),
    row!(20, Leg::Operator, SessionAction::ReadyDeadlineMissed, 190),
    row!(21, Leg::Either, SessionAction::BackOff, 191),
    // One row with two codes: a node's `close` arrives as 1000 and its
    // `reject` as 1011, each with the node's own reason.
    row!(22, Leg::Operator, SessionAction::ParseReasonNotCode, 192),
    row!(23, Leg::Operator, SessionAction::ParseReasonNotCode, 192),
    row!(24, Leg::Either, SessionAction::NormalEnd, 193),
    row!(25, Leg::Node, SessionAction::StandBack, 0),
    row!(26, Leg::Either, SessionAction::LeftNet, 0),
];

/// A close as podssh received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayClose {
    pub code: u16,
    /// Kept when it is empty: a `1006` with no reason says that the socket
    /// went away with no closing handshake.
    pub reason: String,
    pub clean: bool,
}

/// What podssh makes of a close.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classified {
    /// `None` when no row matches: the close is reported as unmatched, not
    /// forced into a reverse row that never applied.
    pub row: Option<CloseRow>,
    /// Whether the relay connection may be made again.
    pub retry: Retry,
    /// Whether the close ends the session or the socket.
    pub session: SessionAction,
    /// The code as received, matched or not.
    pub code: u16,
    /// The reason as received, safe to print: no control character, and within
    /// the relay's own cap of 100 characters and 123 bytes.
    pub reason: String,
}

impl Classified {
    /// The message for a user. It names the code and the reason as received:
    /// the reason is what a user acts on. It never holds a token.
    pub fn message(&self) -> String {
        let reason = if self.reason.is_empty() { "(no reason)" } else { self.reason.as_str() };
        match self.row {
            Some(row) => format!(
                "relay closed {} {} ({}{}): {}",
                self.code,
                reason,
                match row.observed_by {
                    Leg::Either => "either leg",
                    Leg::Node => "node leg, possibly forwarded to the operator",
                    Leg::Operator => "operator leg",
                },
                if row.spec_line == 0 { String::new() } else { format!(", spec line {}", row.spec_line) },
                row.action.explain()
            ),
            None => format!(
                "relay closed {} {}: the relay's table has no row for it; \
                 the forward close set is unpublished, so no row applies",
                self.code, reason
            ),
        }
    }
}

/// Classify a close by its code and its reason: the contract says to parse the
/// reason, not the code.
pub fn classify(close: &RelayClose) -> Classified {
    let needle = close.reason.trim().to_lowercase();
    // A podrelay distinguishes a full node from one that did not join.
    let needle = if close.code == 1011 && needle == pod_relay_core::contract::ssh::reverse::NODE_SESSION_CAP {
        "node unavailable"
    } else {
        needle.as_str()
    };
    let row = CLOSE_ROWS
        .iter()
        .find(|row| row.code == close.code && needle.eq_ignore_ascii_case(row.reason))
        // The node-supplied row carries the node's own words: a refusal in
        // them is still that row, for the two codes that it names.
        .or_else(|| {
            let node_supplied = matches!(close.code, 1000 | 1011)
                && (needle == "node-supplied" || needle == "node supplied" || is_a_node_refusal(&close.reason));
            node_supplied.then(|| CLOSE_ROWS.iter().find(|r| r.code == close.code && r.spec_line == 192)).flatten()
        })
        // The code alone, only where it names one action. `1001` (stopped or
        // expired) and `1003` (six rows) are never matched without their
        // reason: a guess would mint a new pair after a revocation.
        .or_else(|| match close.code {
            1008 => CLOSE_ROWS.iter().find(|r| r.code == 1008),
            1009 => CLOSE_ROWS.iter().find(|r| r.code == 1009),
            1013 => CLOSE_ROWS.iter().find(|r| r.code == 1013),
            _ => None,
        });

    let session = row.map(|r| r.action).unwrap_or(SessionAction::Unknown);
    let retry = match session {
        // A fault of the node's own bytes: a reconnection would hide a codec
        // defect behind a loop.
        SessionAction::FixCodec
        | SessionAction::DoNotSendText
        | SessionAction::AnswerReadyFirst
        | SessionAction::AlwaysPrefixFullId
        | SessionAction::ShrinkControl
        | SessionAction::ChunkTo64K
        | SessionAction::Unknown
        | SessionAction::SlowDown => Retry::Never,
        // One session passed the relay's cap: the socket is fine.
        SessionAction::OpenNewSession => Retry::NewSession,
        // The pair is over; no session on it opens again.
        SessionAction::MintNewPair => Retry::NewPair,
        // Revocation ran: retrying the name is what the row forbids.
        SessionAction::Stop | SessionAction::LeftNet | SessionAction::NormalEnd | SessionAction::ParseReasonNotCode => {
            Retry::Never
        }
        SessionAction::ReopenSession | SessionAction::WaitForReady | SessionAction::ReadyDeadlineMissed => {
            Retry::NewSession
        }
        SessionAction::RetryOpen
        | SessionAction::WaitAndRetry
        | SessionAction::Reconnect
        | SessionAction::ReconnectNode
        | SessionAction::ReconnectSocket
        | SessionAction::StandBack
        | SessionAction::BackOff => Retry::Reconnect,
    };

    // The reason comes from the network: printed through the one definition
    // of safe text, and cut on a character boundary.
    let reason = super::control::truncate_reason(&pod_core::text::one_line(&close.reason));
    Classified { row: row.copied(), retry, session, code: close.code, reason }
}

/// Whether the resumable layer carries a session on after this close of
/// its link (podssh T-153). A lost or failed socket, a node that went away or was
/// slow, and the relay's own limits are resumed: the layer's offsets make a
/// dropped frame harmless, so `relay backpressure` is resumed too. A stop, an
/// expired pair, and a fault of podssh's own bytes are not: the same close
/// would come again. A close that matches no row is resumed, but for the
/// codes that name a fault of the bytes or a policy (`1001` to `1003`,
/// `1007` to `1010`) and an application's code (4000 and up).
pub fn resumes(close: &RelayClose) -> bool {
    match classify(close).session {
        SessionAction::Stop
        | SessionAction::LeftNet
        | SessionAction::MintNewPair
        | SessionAction::FixCodec
        | SessionAction::AnswerReadyFirst
        | SessionAction::DoNotSendText
        | SessionAction::WaitForReady
        | SessionAction::ShrinkControl
        | SessionAction::AlwaysPrefixFullId
        | SessionAction::ChunkTo64K => false,
        // A stale id closed the node's socket, and the relay ended each of
        // its sessions with it: the node connects again (podssh T-409), and a new
        // session is the resume that the row asks for (podssh T-410).
        SessionAction::ReopenSession
        | SessionAction::Reconnect
        | SessionAction::OpenNewSession
        | SessionAction::SlowDown
        | SessionAction::RetryOpen
        | SessionAction::WaitAndRetry
        | SessionAction::ReconnectNode
        | SessionAction::ReconnectSocket
        | SessionAction::ReadyDeadlineMissed
        | SessionAction::BackOff
        // The relay gives an operator `1011 node disconnected` here; one that
        // hears the row itself has a node to resume on.
        | SessionAction::StandBack
        // A node's `close` or `reject`, or a normal end, with no `CLOSE`
        // record of the layer before it: the far end may still keep the
        // session, and its handshake says whether it does.
        | SessionAction::ParseReasonNotCode
        | SessionAction::NormalEnd => true,
        SessionAction::Unknown => !matches!(close.code, 1001..=1003 | 1007..=1010 | 4000..),
    }
}

/// How a Close ends a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairEnd {
    /// Its owner stopped it.
    Stopped,
    Expired,
    /// Its net let the key or the node go.
    LeftNet,
}

/// Whether `close` says that the pair is over, and how. Each other Close, also
/// one that names a fault of the bytes or that no row knows, says nothing of
/// the next socket.
pub fn pair_end(close: &RelayClose) -> Option<PairEnd> {
    match classify(close).session {
        SessionAction::Stop => Some(PairEnd::Stopped),
        SessionAction::MintNewPair => Some(PairEnd::Expired),
        SessionAction::LeftNet => Some(PairEnd::LeftNet),
        _ => None,
    }
}

/// Whether a reason reads as a node's refusal. A small closed set: the row
/// names a refusal, a closed port, a refusal to start, and no string; to
/// accept any reason would make each unmatched close a node's refusal.
fn is_a_node_refusal(reason: &str) -> bool {
    const REFUSALS: &[&str] = &[
        "connection refused",
        "refused",
        "rejected",
        "closed",
        "target closed",
        "no route to host",
        "not listening",
        "eof",
        "session closed",
    ];
    REFUSALS.contains(&reason)
}

/// How long the read for the relay's Close behind a failed ping may take: a
/// slow host reads it later than a fast one (PodUtils/podssh#360, ask 4).
pub const LOOK_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// The most bytes of payload that the read for the relay's Close may pass:
/// a relay can send the data of other sessions first, in frames of 64 KiB
/// and more.
pub const LOOK_BYTES: usize = 4 * 1024 * 1024;

/// The relay's Close that waits, read, behind a ping that failed: a relay
/// that closes the socket can break the ping's write before the node reads
/// its Close, and that Close says why. A short read prefers it to the
/// failed ping. The read is bounded by [`LOOK_WAIT`] and by [`LOOK_BYTES`]
/// of payload, not by a count of frames; a read that fails ends it with
/// no Close.
pub async fn pending<S>(session: &pod_ws::session::RelaySession<S>) -> Option<RelayClose>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + 'static,
{
    let look = async {
        let mut passed = 0usize;
        while passed <= LOOK_BYTES {
            match session.read_frame().await {
                Ok(f) if f.opcode == pod_ws::frame::OPCODE_CLOSE => return Some(f.payload),
                Ok(f) => passed += f.payload.len(),
                Err(_) => return None,
            }
        }
        None
    };
    let payload = tokio::time::timeout(LOOK_WAIT, look).await.ok().flatten()?;
    let (code, reason) = pod_ws::session::close_code_and_reason(&payload);
    Some(RelayClose { code: code.unwrap_or(1005), reason, clean: true })
}
