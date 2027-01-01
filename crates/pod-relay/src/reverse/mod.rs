//! The reverse road (feature `pair`): its codecs (the framing of each leg,
//! the control messages, the close table, the state of each session) and its
//! runners, the node (podssh T-079) and the operator (podssh T-080); the node's far end of
//! the resumable layer (podssh T-153); a node's handlers of a TCP target and of a
//! UDP one (podssh T-168); the check of a roost's sshd (podssh T-166); and an operator's
//! legs with a token of one leg each, where podssh's relay role registers
//! them (podssh T-615); and the queue of a socket's data, a turn for each session
//! (podssh T-648), which both ends of a reverse socket use; and a node's ask for
//! sessions readied ahead, where the role offers them (podssh T-650); and an
//! operator's session over several relays, each with a pair of the node
//! ([`several`]). The
//! plain mode of podnet is the same API with no layer and no channel: a
//! handler of a TCP or Unix target ([`local`]), the half close of a node's
//! session (`Settings::half_close`) and the wait of an operator for the
//! node's last bytes (`OperatorLimits::eof_idle`).

mod broken;
pub mod close_say;
pub mod closes;
pub mod control;
pub mod e2e;
pub mod fair;
pub mod framing;
pub mod layered;
pub mod legs;
pub use crate::liveness;
pub mod local;
pub mod node;
mod node_words;
mod older;
pub mod operator;
mod route;
pub mod routes;
pub mod said;
pub mod serve;
pub mod sessions;
pub mod several;
pub mod spares;
pub mod sshd;
pub mod state;
pub mod step;
pub mod stopped;
pub mod tcp;
pub mod udp;
pub mod unix_target;
mod watch;
pub mod wire;

pub use closes::{PairEnd, RelayClose};
pub use e2e::E2e;
pub use framing::SessionId;
pub use layered::Layered;

pub use local::{ChannelHandler, LocalHandler, Target, channel};
pub use node::{Exit, Handler, Next, NodeConfig, Opening, QUEUE_BYTES, RepairHook, after_close, held_line, run};
pub use operator::{EOF_IDLE, OperatorConfig, OperatorLimits, Outcome};
pub use said::Said;
pub use serve::{DRAIN, End, FIRST_CONFLICT, HALF_CLOSE_IDLE, LOST_HOLD, Settings, serve};
pub use state::NodeState;
pub use step::{By, Step, Steps};
pub use tcp::TcpHandler;
pub use udp::UdpHandler;
pub use wire::Wire;
