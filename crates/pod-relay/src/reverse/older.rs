//! Whose the older socket of a node's name is. A relay takes one node socket
//! for a name, and answers `409` to a second one. A node whose link was lost
//! meets its own old socket there, which a relay can hold for minutes: it asks
//! the relay to replace that socket (`?replace=1`), and joins at once. A
//! relay that does not know the ask answers `409` as before.
//!
//! The rule that keeps two programs with one pair from throwing each other
//! out for ever: a node asks only for a socket of its own, and a node that
//! was replaced asks no more. It says so once, and then waits for the name as
//! after a `409`.

use pod_relay_core::contract::ssh::reverse::{REPLACE, REPLACED};

use super::serve::{End, Settings};

/// The line of a node that a newer one replaced.
pub const STANDS_BACK: &str = "another node of this pair took the name (relay close 1001: node replaced); this node \
                               waits for the name, and does not take it back";

/// What a node knows of the older socket of its name.
#[derive(Debug)]
pub(super) struct Older {
    /// The caller says that an older socket is its own.
    said: bool,
    /// This node lost its own link with no Close.
    lost: bool,
    /// A newer node replaced this one.
    replaced: bool,
}

impl Older {
    /// A node that starts, with what its caller says of an older socket.
    pub fn new(said: bool) -> Older {
        Older { said, lost: false, replaced: false }
    }

    /// A node that starts with `settings`.
    pub fn of(settings: &Settings) -> Older {
        Older { replaced: settings.yields, ..Older::new(settings.replace) }
    }

    /// The path of the next socket of the pair `name`, which asks for a
    /// replacement when an older socket is this node's own.
    pub fn path(&self, name: &str) -> Result<String, String> {
        let path = crate::relay::node_path(name)?;
        let own = (self.said || self.lost) && !self.replaced;
        Ok(if own { format!("{path}?{REPLACE}") } else { path })
    }

    /// A socket that served ended: whether a newer node replaced it. After
    /// another Close, the relay let the socket go itself.
    pub fn ended(&mut self, end: &End) -> bool {
        self.lost = matches!(end, End::Failed(_));
        let now = matches!(end, End::Closed(close) if close.code == REPLACED.code
            && close.reason.trim().eq_ignore_ascii_case(REPLACED.reason));
        self.replaced |= now;
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reverse::RelayClose;
    use pod_ws::SessionError;

    fn closed(code: u16, reason: &str) -> End {
        End::Closed(RelayClose { code, reason: reason.into(), clean: true })
    }

    fn lost() -> End {
        End::Failed(SessionError::ClosedWithoutClose("the link went".into()))
    }

    /// The path of the next socket after `ends`, for a caller that says
    /// `said`.
    fn after(said: bool, ends: &[End]) -> String {
        let mut older = Older::new(said);
        for end in ends {
            older.ended(end);
        }
        older.path("p-1").expect("a path")
    }

    #[test]
    fn a_node_asks_for_a_replacement_of_its_own_socket_alone() {
        assert_eq!(after(false, &[]), "/v1/node/p-1", "the first socket");
        assert_eq!(after(true, &[]), "/v1/node/p-1?replace=1", "the caller says so");
        assert_eq!(after(false, &[lost()]), "/v1/node/p-1?replace=1", "a lost link");
        assert_eq!(after(false, &[closed(1012, "relay restarting")]), "/v1/node/p-1", "the relay let it go");
        assert_eq!(after(false, &[lost(), closed(1011, "socket error")]), "/v1/node/p-1");
    }

    #[test]
    fn a_replaced_node_never_asks_again() {
        let replaced = || closed(1001, "Node replaced ");
        assert!(Older::new(true).ended(&replaced()));
        assert!(!Older::new(true).ended(&closed(1001, "pair expired")));
        for said in [false, true] {
            assert_eq!(after(said, &[replaced()]), "/v1/node/p-1");
            assert_eq!(after(said, &[replaced(), lost()]), "/v1/node/p-1", "a lost link, later");
        }
        let yields = Settings { replace: true, yields: true, ..Settings::default() };
        let mut older = Older::of(&yields);
        assert_eq!(older.path("p-1").expect("a path"), "/v1/node/p-1", "it lost the name before");
        older.ended(&lost());
        assert_eq!(older.path("p-1").expect("a path"), "/v1/node/p-1", "nor after a lost link");
        assert!(Older::new(true).path("a/b").is_err(), "a name that changes the path");
    }
}
