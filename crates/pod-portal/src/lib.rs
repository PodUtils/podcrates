//! A server of plain WebSockets (RFC 6455) that copies each one to a TCP
//! target that its start names. TLS ends in front of it.
//!
//! * [`Settings`] and [`Portal`]: the server, its accept loop and its
//!   planned stop;
//! * [`Token`]: the header of the token and the compare of its digest;
//! * [`Target`]: a name with a fixed address or with an [`Owner`] file, which
//!   each connection reads again;
//! * [`Code`]: the stable word of each answer before the upgrade;
//! * [`Status`]: the counts, the targets and the open connections;
//! * [`Note`]: one line of the log, which the caller writes;
//! * `node` (feature `node`): the node and the operator of a pair of a relay, for
//!   a target that no WebSocket from outside can reach.
//!
//! A client can open a connection ahead of its login, with `?dial=lazy` in the
//! query of the upgrade: its target is dialed at its first data.
//!
//! With [`Settings::resume`], a client can ask for a session that goes on after a
//! broken WebSocket, with `?session=new` and `?session=resume`.
//!
//! A request shows its token before the server tells anything of its state.
//! A connection with no token yet takes no slot of the open connections. A
//! head that is too large or malformed is refused with no check of a token:
//! that answer tells nothing of the state either.

mod ahead;
mod carry;
mod code;
mod conn;
mod host;
#[cfg(target_os = "linux")]
mod hung;
mod layer;
#[cfg(target_os = "linux")]
mod listeners;
mod memory;
#[cfg(feature = "node")]
pub mod node;
mod note;
mod owner;
mod portal;
#[cfg(target_os = "linux")]
mod process;
#[cfg(target_os = "linux")]
mod program;
mod queue;
mod quiet;
mod stall;
mod state;
mod target;
mod token;
mod waiting;

pub use code::Code;
#[cfg(target_os = "linux")]
pub use hung::{HungEnded, OldServer};
pub use memory::Fits;
pub use note::{Note, Notes};
pub use owner::{By, Inside, Owner, Proof};
pub use portal::{Bounds, MESSAGE_MOST, Portal, Settings};
pub use state::{ConnectionStatus, Started, Status, TargetStatus};
pub use target::{Target, To};
pub use token::{Form, Token};
