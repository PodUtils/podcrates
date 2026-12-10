//! Why a connection could not be opened: a [`DialError`], which names what
//! failed and the address or the proxy, and never a credential. Each one
//! becomes a [`pod_core::Failure`] with its stage and its class, and stays
//! its cause, so that a caller reads the variant and its cut back.

use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use pod_core::failure::{lead, strip_lead};
use pod_core::{Class, Failure, Stage};

use crate::cut::Cut;

/// Why a connection could not be opened. Every message names what failed and
/// the address or proxy involved, and never a credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialError {
    /// The target or proxy name is not usable (empty, or contains whitespace
    /// or control characters that would break the request).
    InvalidTarget(String),
    /// The proxy settings in the environment could not be understood.
    BadProxy(String),
    /// The name did not resolve (direct connections only): the line of the
    /// resolver, and its typed cause when it gave one (the kinds of
    /// `pod_dns::Unresolved`, an error of I/O of the system resolver). The
    /// line holds the words of the cause, so the cause is not the
    /// [`source`](std::error::Error::source) of the error: read it with
    /// [`DialError::cause`].
    Resolve { host: String, detail: String, cause: Option<TypedCause> },
    /// The screen of the dialer ([`crate::Screen`]) denied each address of
    /// the host: each address with its rule. No address was dialed.
    Denied { host: String, detail: String },
    /// Every address failed; the cut of the last one, and the kind of its
    /// error of I/O whole, for a caller that tells more kinds apart than
    /// the cuts (an unreachable network or host, a refusal of this host's
    /// rules).
    Connect { target: String, detail: String, cut: Option<Cut>, kind: Option<std::io::ErrorKind> },
    /// A step did not finish in time: the stage of the step (the proxy, the
    /// connection, the resolution).
    Timeout { step: String, after: Duration, stage: Stage },
    /// The proxy itself could not be reached.
    ProxyUnreachable { proxy: String, detail: String },
    /// The proxy answered CONNECT with a status other than 2xx; a SOCKS5
    /// proxy's refusal carries the HTTP status of the same case (403 for its
    /// rules, 407 for its authentication, 502 for the rest). The status 0: a
    /// dialer of the caller refused at the proxy and gave no status.
    ///
    /// `body` is the first line of the body of the answer, kept apart from
    /// the `reason`. A body of markup is a page of a proxy or a gateway: it
    /// is said as [`pod_core::text::PROXY_PAGE`], never whole.
    ProxyRefused { proxy: String, target: String, status: u16, reason: String, body: Option<String> },
    /// The proxy did not answer as its protocol says.
    ProxyProtocol { proxy: String, detail: String },
    /// The command of a proxy (`+exec:`) ended before it wrote a byte: the
    /// word of the command that a message shows (empty when it shows none),
    /// the status in words (`127 (not found)`, `by signal 9`), and the last
    /// line of its stderr (it can hold the words of the command: a caller
    /// hides [`crate::Proxy::secret_parts`] in it).
    ProxyExited { word: String, status: String, said: String },
    /// The proxy does not know the SOCKS5 command 0x83, UDP in the stream
    /// (reply 0x07). `UDP ASSOCIATE` is the other way.
    UdpRefused { proxy: String },
}

impl std::fmt::Display for DialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DialError::InvalidTarget(why) => write!(f, "invalid destination: {why}"),
            DialError::BadProxy(why) => write!(f, "the proxy setting is not usable: {why}"),
            // A detail of a dialer of the caller can say the same words.
            DialError::Resolve { host, detail, .. } => f.write_str(&lead(&format!("could not resolve {host}"), detail)),
            DialError::Denied { host, detail } => write!(f, "each address of {host} is denied: {detail}"),
            DialError::Connect { target, detail, .. } => {
                f.write_str(&lead(&format!("could not connect to {target}"), detail))
            }
            DialError::Timeout { step, after, .. } => write!(f, "{step} timed out after {}s", after.as_secs()),
            DialError::ProxyUnreachable { proxy, detail } => {
                // A detail of another dialer can name the proxy again.
                let detail = strip_lead(detail, &format!("could not connect to {proxy}"));
                write!(f, "could not reach {}: {detail}", the_proxy(proxy))
            }
            // The status 0: a dialer of the caller gave no status.
            DialError::ProxyRefused { proxy, target, status, reason, body } => {
                write!(f, "{} refused CONNECT {target}", the_proxy(proxy))?;
                let said = refusal_words(*status, reason, body.as_deref());
                if said.is_empty() { Ok(()) } else { write!(f, ": {said}") }
            }
            DialError::ProxyProtocol { proxy, detail } => {
                write!(f, "{} did not answer as its protocol says: {detail}", the_proxy(proxy))
            }
            DialError::ProxyExited { word, status, said } => {
                let command =
                    if word.is_empty() { "the proxy command".into() } else { format!("the proxy command {word}") };
                write!(f, "{command} exited {status} before it answered")?;
                if !said.is_empty() {
                    write!(f, ": {said}")?;
                }
                Ok(())
            }
            DialError::UdpRefused { proxy } => {
                write!(f, "the proxy {proxy} does not know the SOCKS5 command UDP in the stream (reply 7)")
            }
        }
    }
}

/// "the proxy P", or "the proxy" when a dialer of the caller did not name it.
fn the_proxy(proxy: &str) -> String {
    if proxy.is_empty() { "the proxy".into() } else { format!("the proxy {proxy}") }
}

impl std::error::Error for DialError {}

impl DialError {
    /// The stage of the path that broke, and what a caller can do about it.
    pub fn stage_and_class(&self) -> (Stage, Class) {
        match self {
            DialError::InvalidTarget(_) => (Stage::Connect, Class::Usage),
            DialError::BadProxy(_) => (Stage::Proxy, Class::Config),
            DialError::Resolve { .. } => (Stage::Dns, Class::Unavailable),
            // The caller's rules: another try of the same host is refused too.
            DialError::Denied { .. } => (Stage::Dns, Class::Policy),
            DialError::Connect { cut: Some(Cut::TimedOut), .. } => (Stage::Connect, Class::Timeout),
            DialError::Connect { .. } => (Stage::Connect, Class::Unavailable),
            DialError::Timeout { stage, .. } => (*stage, Class::Timeout),
            DialError::ProxyUnreachable { .. } => (Stage::Proxy, Class::Unavailable),
            // The far side of the proxy, as a 502: another host may get through.
            DialError::ProxyRefused { status: 500..=599, .. } => (Stage::Proxy, Class::Unavailable),
            // Its authentication (407) or its rules (403, 405).
            DialError::ProxyRefused { .. } => (Stage::Proxy, Class::Refused),
            DialError::ProxyProtocol { .. } => (Stage::Proxy, Class::Protocol),
            // Another start of the command can work; one that is not found
            // is held (`EXEC_HOLD`).
            DialError::ProxyExited { .. } => (Stage::Proxy, Class::Unavailable),
            DialError::UdpRefused { .. } => (Stage::Proxy, Class::Unsupported),
        }
    }
}

/// What follows "refused CONNECT TARGET": the status (none for 0), the
/// reason, and the body in the words of a line ([`pod_core::text::body_said`]).
fn refusal_words(status: u16, reason: &str, body: Option<&str>) -> String {
    let said = body.and_then(|body| pod_core::text::body_said(body, MAX_BODY_SAID));
    let mut parts: Vec<String> = Vec::new();
    for part in [Some(reason.to_string()), said] {
        if let Some(part) = part.filter(|p| !p.is_empty() && !parts.contains(p)) {
            parts.push(part);
        }
    }
    let words = parts.join(": ");
    match (status, words.is_empty()) {
        (0, _) => words,
        (_, true) => status.to_string(),
        _ => format!("{status} {words}"),
    }
}

/// The most bytes of a body that a line says.
const MAX_BODY_SAID: usize = 512;

impl DialError {
    /// The failure `failure` of the resolver for `host`: the line is its
    /// chain, and the cause is its innermost typed cause
    /// ([`Failure::into_root`]).
    pub fn resolve(host: &str, failure: Failure) -> DialError {
        let detail = failure.chain();
        let cause = failure.into_root().1.map(TypedCause::from);
        DialError::Resolve { host: host.to_string(), detail, cause }
    }

    /// The typed cause of the error, when it keeps one: a caller downcasts
    /// it (`pod_dns::Unresolved`, [`std::io::Error`]) and reads the kinds
    /// with no parse of the line.
    pub fn cause(&self) -> Option<&TypedCause> {
        match self {
            DialError::Resolve { cause, .. } => cause.as_ref(),
            _ => None,
        }
    }

    /// True when the proxy itself failed (its setting, its connection, its
    /// protocol, its command, its time limit): each target through it fails
    /// the same way. A refusal of one target (`ProxyRefused`) is not.
    pub fn at_proxy(&self) -> bool {
        matches!(
            self,
            DialError::BadProxy(_)
                | DialError::ProxyUnreachable { .. }
                | DialError::ProxyProtocol { .. }
                | DialError::ProxyExited { .. }
                | DialError::Timeout { stage: Stage::Proxy, .. }
        )
    }

    /// The error of a dial in the causes of `failure`, when one is.
    pub fn of_failure(failure: &Failure) -> Option<&DialError> {
        let mut next = std::error::Error::source(failure);
        while let Some(e) = next {
            if let Some(dial) = e.downcast_ref::<DialError>() {
                return Some(dial);
            }
            next = e.source();
        }
        None
    }
}

/// The typed cause of a [`DialError`], shared, so that the error stays
/// `Clone`. Two causes are equal when their words are equal.
#[derive(Clone)]
pub struct TypedCause(Arc<dyn Error + Send + Sync + 'static>);

impl TypedCause {
    pub fn new(cause: impl Into<Box<dyn Error + Send + Sync + 'static>>) -> TypedCause {
        TypedCause(Arc::from(cause.into()))
    }

    /// The cause as an error.
    pub fn get(&self) -> &(dyn Error + Send + Sync + 'static) {
        &*self.0
    }

    /// The cause as `T`, when it is one.
    pub fn downcast_ref<T: Error + 'static>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
    }
}

impl From<Box<dyn Error + Send + Sync + 'static>> for TypedCause {
    fn from(cause: Box<dyn Error + Send + Sync + 'static>) -> TypedCause {
        TypedCause(Arc::from(cause))
    }
}

impl std::fmt::Debug for TypedCause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.0, f)
    }
}

impl std::fmt::Display for TypedCause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&*self.0, f)
    }
}

impl PartialEq for TypedCause {
    fn eq(&self, other: &TypedCause) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.to_string() == other.0.to_string()
    }
}

impl Eq for TypedCause {}

/// The failure of a dial, with the error as its cause: [`Cut::of_failure`]
/// and a downcast read it back.
impl From<DialError> for Failure {
    fn from(e: DialError) -> Failure {
        let (stage, class) = e.stage_and_class();
        Failure::caused(stage, class, "opening the connection", e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_has_its_stage_and_class_and_stays_the_cause() {
        let refused = DialError::ProxyRefused {
            proxy: "proxy.example:3128".into(),
            target: "relay.example:443".into(),
            status: 407,
            reason: "Proxy Authentication Required".into(),
            body: None,
        };
        let failure = Failure::from(refused.clone());
        assert_eq!((failure.stage, failure.class), (Stage::Proxy, Class::Refused));
        assert_eq!(failure.text(), "opening the connection");
        assert_eq!(
            failure.chain(),
            "opening the connection: the proxy proxy.example:3128 refused CONNECT relay.example:443: 407 Proxy Authentication Required"
        );
        let cause = std::error::Error::source(&failure).and_then(|e| e.downcast_ref::<DialError>());
        assert_eq!(cause, Some(&refused));
        let gateway = DialError::ProxyRefused {
            proxy: "p:1".into(),
            target: "t:2".into(),
            status: 502,
            reason: "".into(),
            body: None,
        };
        assert_eq!(gateway.stage_and_class(), (Stage::Proxy, Class::Unavailable));
        let late =
            DialError::Timeout { step: "resolving relay.example".into(), after: Duration::ZERO, stage: Stage::Dns };
        assert_eq!(late.stage_and_class(), (Stage::Dns, Class::Timeout));
        let silent =
            DialError::Connect { target: "t:2".into(), detail: "d".into(), cut: Some(Cut::TimedOut), kind: None };
        assert_eq!(silent.stage_and_class(), (Stage::Connect, Class::Timeout));
        assert_eq!(DialError::InvalidTarget("x".into()).stage_and_class(), (Stage::Connect, Class::Usage));
        assert_eq!(DialError::BadProxy("x".into()).stage_and_class(), (Stage::Proxy, Class::Config));
        let exited = DialError::ProxyExited {
            word: "/nonexist/prog".into(),
            status: "127 (not found)".into(),
            said: "sh: 1: /nonexist/prog: not found".into(),
        };
        assert_eq!(exited.stage_and_class(), (Stage::Proxy, Class::Unavailable));
        assert_eq!(
            exited.to_string(),
            "the proxy command /nonexist/prog exited 127 (not found) before it answered: sh: 1: /nonexist/prog: not found"
        );
        let quiet = DialError::ProxyExited { word: String::new(), status: "3".into(), said: String::new() };
        assert_eq!(quiet.to_string(), "the proxy command exited 3 before it answered");
    }

    /// The proxy itself failed: each target through it fails the same way.
    #[test]
    fn a_failure_of_the_proxy_itself_is_told_from_a_refusal_of_a_target() {
        let unreachable = DialError::ProxyUnreachable { proxy: "p:1".into(), detail: "refused".into() };
        let late = DialError::Timeout { step: "the proxy".into(), after: Duration::ZERO, stage: Stage::Proxy };
        let refused = DialError::ProxyRefused {
            proxy: "p:1".into(),
            target: "t:2".into(),
            status: 403,
            reason: "".into(),
            body: None,
        };
        let connect = DialError::Connect { target: "t:2".into(), detail: "d".into(), cut: None, kind: None };
        assert!(unreachable.at_proxy() && late.at_proxy() && DialError::BadProxy("x".into()).at_proxy());
        assert!(!refused.at_proxy() && !connect.at_proxy());
        let wrapped = Failure::caused(Stage::Proxy, Class::Unavailable, "GET https://x/", Failure::from(unreachable));
        assert!(DialError::of_failure(&wrapped).is_some_and(DialError::at_proxy));
        assert!(DialError::of_failure(&Failure::new(Stage::Tls, Class::Timeout, "t")).is_none());
    }

    /// The failure of a resolver keeps its line and its typed cause; the
    /// cause is not a source, so a join says the line once (T-1840).
    #[test]
    fn a_resolve_error_keeps_the_typed_cause_of_the_resolver() {
        let io = std::io::Error::other("Name or service not known");
        let failure = Failure::caused(
            Stage::Dns,
            Class::Unavailable,
            "resolving x.invalid",
            Failure::io(Stage::Dns, "system resolver", io),
        );
        let err = DialError::resolve("x.invalid", failure);
        assert_eq!(
            err.to_string(),
            "could not resolve x.invalid: resolving x.invalid: system resolver: Name or service not known"
        );
        let cause =
            err.cause().and_then(|c| c.downcast_ref::<std::io::Error>()).expect("the error of I/O is the cause");
        assert_eq!(cause.kind(), std::io::ErrorKind::Other);
        assert!(std::error::Error::source(&err).is_none());
        assert_eq!(err.clone(), err, "a clone is equal");
        let joined = pod_core::failure::joined(&Failure::from(err.clone()));
        assert_eq!(joined.matches("Name or service not known").count(), 1, "{joined}");
        let bare = DialError::resolve("x.invalid", Failure::new(Stage::Dns, Class::Unavailable, "no addresses"));
        assert!(bare.cause().is_none() && bare != err);
        assert!(DialError::BadProxy("x".into()).cause().is_none());
    }

    /// A detail that says the words of the error already is not said
    /// twice (PodUtils/podnet#658).
    #[test]
    fn the_words_of_a_dial_error_are_said_once() {
        // A detail of another dialer that names the proxy again
        // (PodUtils/podnet#707, ask 6).
        let detail = "could not connect to 127.0.0.1:1: Connection refused (os error 111)".to_string();
        let unreachable = DialError::ProxyUnreachable { proxy: "127.0.0.1:1".into(), detail };
        assert_eq!(unreachable.to_string(), "could not reach the proxy 127.0.0.1:1: Connection refused (os error 111)");
        // A refusal at the proxy with no status, from a dialer of the caller.
        let refused = DialError::ProxyRefused {
            proxy: "http://p:1".into(),
            target: "x:443".into(),
            status: 0,
            reason: "refused".into(),
            body: None,
        };
        assert_eq!(refused.to_string(), "the proxy http://p:1 refused CONNECT x:443: refused");
        assert_eq!(refused.stage_and_class(), (Stage::Proxy, Class::Refused));
        let unnamed = DialError::ProxyUnreachable { proxy: String::new(), detail: "no answer".into() };
        assert_eq!(unnamed.to_string(), "could not reach the proxy: no answer");
        let detail = "could not resolve nowhere.invalid: system resolver: no answer".to_string();
        let resolve = DialError::Resolve { host: "nowhere.invalid".into(), detail: detail.clone(), cause: None };
        assert_eq!(resolve.to_string(), detail);
        let detail = "could not connect to 127.0.0.1:1: refused".to_string();
        let connect =
            DialError::Connect { target: "127.0.0.1:1".into(), detail: detail.clone(), cut: None, kind: None };
        assert_eq!(connect.to_string(), detail);
        let connect =
            DialError::Connect { target: "127.0.0.1:1".into(), detail: "refused".into(), cut: None, kind: None };
        assert_eq!(connect.to_string(), detail);
    }
}
