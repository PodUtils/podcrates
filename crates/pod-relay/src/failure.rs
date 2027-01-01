//! Each error of the relay client as a `pod_core::Failure`: a stage and a
//! class that tell the caller what it can do. A failure of the connection
//! keeps the stage of `pod-ws` (the proxy, DNS, TLS, the WebSocket); the
//! answers of the relay itself (its token, its refusals, its pairs) are at
//! the stage `Relay`. The error stays the cause where it is one, so that a
//! caller that knows the crate reads its kind.

use pod_core::{Class, Failure, Stage};
use pod_ws::ConnectError;

use crate::health::HealthError;
use crate::open::{self, OpenError};
use crate::token::TokenError;

/// The stage and the class of a failed connection.
fn of_connect(e: &ConnectError) -> (Stage, Class) {
    e.stage_and_class()
}

/// The stage and the class of a failure to get a token.
pub fn token(e: &TokenError) -> (Stage, Class) {
    match e {
        TokenError::BadEnvironment => (Stage::Relay, Class::Usage),
        TokenError::Connect(c) => of_connect(c),
        TokenError::RateLimited { .. } => (Stage::Relay, Class::TempFail),
        TokenError::NotIssued { .. } => (Stage::Relay, Class::Unsupported),
        TokenError::Failed { .. } => (Stage::Relay, Class::Unavailable),
        TokenError::BadLease { .. } | TokenError::LeaseElsewhere { .. } => (Stage::Relay, Class::Usage),
    }
}

/// The stage and the class of one host's failure.
pub fn open(e: &OpenError) -> (Stage, Class) {
    match e {
        OpenError::Offline => (Stage::Relay, Class::Policy),
        OpenError::Token(t) => token(t),
        OpenError::Mint(m) => m.stage_and_class(),
        OpenError::Connect { error, .. } => of_connect(error),
        OpenError::Deadline => (Stage::Relay, Class::Timeout),
        OpenError::Held { .. } => (Stage::Relay, Class::TempFail),
    }
}

/// The words of a failure of `stage` and `class`, and nothing else: no host, no
/// address, no path, no name of a pair and no token, for a log or a terminal
/// that must show none. The words of the error itself name the relay. Each
/// error of this crate gives the two: `Failure::from(e)`,
/// [`NotStarted::stage_and_class`](crate::reverse::several::NotStarted::stage_and_class).
pub fn quiet(stage: Stage, class: Class) -> String {
    if let (Stage::Tls, Class::Refused) = (stage, class) {
        return "this host does not trust the certificate of the relay: its name, its time or its CA (tls, refused)"
            .into();
    }
    let part = match stage {
        Stage::Proxy => "the proxy",
        Stage::Dns => "the resolver of names",
        Stage::Connect | Stage::Network => "the network to the relay",
        Stage::Tls => "the TLS with the relay",
        Stage::WebSocket => "the WebSocket to the relay",
        Stage::Quic => "the QUIC to the relay",
        Stage::Relay => "the relay",
        Stage::Session => "the session with the node",
        Stage::Host => "this host",
        other => other.name(),
    };
    let what = match class {
        Class::Usage => "cannot take what was asked",
        Class::Config => "cannot be used as it is set",
        Class::Unavailable | Class::NotFound => "is not available",
        Class::TempFail => "has no room or no node now; try again later",
        Class::Timeout => "did not answer in time",
        Class::Protocol => "gave an answer that is not of its protocol",
        Class::Refused | Class::Revoked => "refused the token or the key",
        Class::Policy => "does not permit it",
        Class::Unsupported | Class::Suite => "does not support it",
        Class::Permission => "has a file with the wrong owner or mode",
        Class::CantCreate | Class::IoErr => "could not write",
        Class::Internal | Class::Data => "failed",
    };
    format!("{part} {what} ({}, {})", stage.name(), class.name())
}

impl From<TokenError> for Failure {
    fn from(e: TokenError) -> Failure {
        let (stage, class) = token(&e);
        Failure::new(stage, class, e.to_string())
    }
}

impl From<&OpenError> for Failure {
    fn from(e: &OpenError) -> Failure {
        let (stage, class) = open(e);
        Failure::new(stage, class, e.lines("the target").join("; "))
    }
}

/// A failed open is classed by its last attempt, which stopped the run.
impl From<&open::Failure> for Failure {
    fn from(f: &open::Failure) -> Failure {
        let (stage, class) = open(f.last());
        Failure::new(stage, class, f.lines("the target").join("; "))
    }
}

impl From<HealthError> for Failure {
    fn from(e: HealthError) -> Failure {
        let (stage, class) = match &e {
            HealthError::Connect(c) => of_connect(c),
            HealthError::Answer { .. } => (Stage::Relay, Class::Protocol),
        };
        Failure::new(stage, class, e.to_string())
    }
}

#[cfg(feature = "pair")]
mod pair {
    use pod_core::{Class, Failure, Stage};

    use crate::pair::PairError;
    use crate::pair::nets::NetError;

    /// The stage and the class of a pairing call that failed.
    pub fn class(e: &PairError) -> (Stage, Class) {
        match e {
            PairError::Connect(c) => c.stage_and_class(),
            PairError::RateLimited { .. } => (Stage::Relay, Class::TempFail),
            PairError::NotIssued { .. } => (Stage::Relay, Class::Unsupported),
            PairError::Forbidden { .. } | PairError::NotMade { .. } | PairError::OwnerRefused { .. } => {
                (Stage::Relay, Class::Refused)
            }
            PairError::NoLabels => (Stage::Relay, Class::Unsupported),
            PairError::NotKept { .. } => (Stage::Relay, Class::TempFail),
            PairError::ShortLived { .. } => (Stage::Relay, Class::Revoked),
            PairError::BadAnswer(_) => (Stage::Relay, Class::Protocol),
            PairError::BadLabel(_) => (Stage::Relay, Class::Usage),
            PairError::Store(_) | PairError::File { .. } => (Stage::Host, Class::Config),
            PairError::Failed { .. } => (Stage::Relay, Class::Unavailable),
        }
    }

    impl From<NetError> for Failure {
        fn from(e: NetError) -> Failure {
            let (stage, class) = match &e {
                NetError::Connect(c) => c.stage_and_class(),
                NetError::NotServed => (Stage::Relay, Class::Unsupported),
                NetError::Refused(refused) if refused.retry => (Stage::Relay, Class::TempFail),
                NetError::Refused(_) => (Stage::Relay, Class::Refused),
                NetError::BadAnswer(_) => (Stage::Relay, Class::Protocol),
            };
            Failure::caused(stage, class, e.to_string(), e)
        }
    }

    impl From<PairError> for Failure {
        fn from(e: PairError) -> Failure {
            let (stage, class) = class(&e);
            Failure::caused(stage, class, e.to_string(), e)
        }
    }
}

#[cfg(feature = "pair")]
pub use pair::class as pair;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_answer_of_the_relay_is_at_the_stage_of_the_relay_with_a_class() {
        let cases = [
            (OpenError::Offline, Class::Policy),
            (OpenError::Deadline, Class::Timeout),
            (OpenError::Held { left: None }, Class::TempFail),
            (OpenError::Token(TokenError::BadEnvironment), Class::Usage),
            (OpenError::Token(TokenError::NotIssued { give: String::new() }), Class::Unsupported),
            (OpenError::Token(TokenError::RateLimited { retry_after: None }), Class::TempFail),
        ];
        for (e, want) in cases {
            let failure = Failure::from(&e);
            assert_eq!((failure.stage, failure.class), (Stage::Relay, want), "{e:?}");
        }
    }

    #[test]
    fn a_failed_connection_keeps_the_stage_of_pod_ws() {
        let refused =
            ConnectError::Refused { status: 403, body: "forward: missing or wrong token".into(), relay: false };
        let want = refused.stage_and_class();
        let e = OpenError::Connect { error: refused, origin: crate::token::Origin::Cache };
        let failure = Failure::from(&e);
        assert_eq!((failure.stage, failure.class), want);
        let failed = open::Failure {
            attempts: vec![open::Tried::unnoted("a", OpenError::Deadline), open::Tried::unnoted("b", e)],
        };
        let failure = Failure::from(&failed);
        assert_eq!((failure.stage, failure.class), want, "the last attempt classes the run");
    }
}
