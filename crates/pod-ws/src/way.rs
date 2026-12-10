//! The way out of each connection that the crate opens, as its caller gives
//! it: the TLS context of the binary (`pod-tls`: the provider, the roots,
//! the kept configurations, the state of ECH), the dialer of each TCP
//! connection (`pod_core::Dial`: direct, a proxy, a relay), the reader of a
//! name's HTTPS record for Encrypted Client Hello (feature `ech`), and the
//! user agent of the binary, and the headers of the caller for a host (a
//! credential of a gate in front of the relay). The crate reads no variable of the
//! environment and keeps no process state: the binary makes one `Way` and
//! shares it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Connected, Dial, Failure, Stage, Target};
use pod_proxy::{Cut, DialError, TlsFailure, TypedCause};
use pod_tls::{Context, Trust};
use tokio::time::Instant;

use crate::client::ConnectError;
use crate::headers::{Extra, Headers};
use crate::session::RelayStream;

/// The way out of each connection, and the TLS of each.
#[derive(Clone)]
pub struct Way {
    /// The TLS context of the binary.
    pub tls: Arc<Context>,
    /// The dialer of each TCP connection.
    pub dial: Arc<dyn Dial>,
    /// The reader of a name's HTTPS record, through the same way out, for a
    /// hello sealed with ECH where the context asks for it.
    #[cfg(feature = "ech")]
    pub records: Arc<dyn pod_tls::ech::Records>,
    /// The `User-Agent` of each request of the crate: `podssh/VERSION`,
    /// `podnet/VERSION`.
    pub user_agent: String,
    /// The headers of the caller for each host, which each road writes
    /// after the relay's token: none by default.
    pub headers: Headers,
}

impl std::fmt::Debug for Way {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Way")
            .field("dial", &self.dial.label())
            .field("user_agent", &self.user_agent)
            .field("headers", &self.headers)
            .finish()
    }
}

impl Way {
    /// A way through `dial`, with the TLS of `tls`, that names itself
    /// `user_agent`. With the feature `ech`, a name's record is not read
    /// until `Way::with_records` gives a reader.
    pub fn new(tls: Arc<Context>, dial: Arc<dyn Dial>, user_agent: impl Into<String>) -> Way {
        Way {
            tls,
            dial,
            #[cfg(feature = "ech")]
            records: Arc::new(pod_tls::ech::NoRecords),
            user_agent: user_agent.into(),
            headers: Headers::default(),
        }
    }

    /// The same way with the headers of the caller for each host.
    pub fn with_headers(mut self, headers: Headers) -> Way {
        self.headers = headers;
        self
    }

    /// The headers of the caller for `host`, checked; with no brackets
    /// around an IPv6 address.
    pub fn extra(&self, host: &str) -> Result<Extra, ConnectError> {
        self.headers.for_host(host.trim_start_matches('[').trim_end_matches(']'))
    }

    /// [`Way::extra`] for a road in cleartext: none unless the caller
    /// allows it ([`Headers::in_cleartext`]).
    pub fn extra_in_cleartext(&self, host: &str) -> Result<Extra, ConnectError> {
        self.headers.for_cleartext(host.trim_start_matches('[').trim_end_matches(']'))
    }

    /// The reader of a name's HTTPS record, for ECH.
    #[cfg(feature = "ech")]
    pub fn with_records(mut self, records: Arc<dyn pod_tls::ech::Records>) -> Way {
        self.records = records;
        self
    }

    /// The name of the way out, as its dialer gives it. Two ways with the
    /// same label are one way to the pool of HTTP/2 connections.
    pub fn label(&self) -> String {
        self.dial.label()
    }

    /// A TCP connection to `host:port` through the dialer, within `limit`.
    pub async fn tcp(&self, host: &str, port: u16, limit: Duration) -> Result<Connected, DialError> {
        let target = Target::new(host, port);
        self.dial.dial(&target, Instant::now() + limit).await.map_err(|f| dial_error(f, &target))
    }

    /// TCP to `host:port` through the dialer, then TLS for `server_name`
    /// with the roots of `trust`, offering `alpn`; and the address that the
    /// TCP reached. With the feature `ech`, the hello is sealed where the
    /// context asks for it and the name publishes a list.
    pub async fn open_tls(
        &self,
        host: &str,
        port: u16,
        server_name: &str,
        trust: &Trust,
        limit: Duration,
        alpn: &[&[u8]],
    ) -> Result<(RelayStream, Option<SocketAddr>), ConnectError> {
        // The configuration and the name are checked before anything connects.
        self.tls.config_for(trust).map_err(ConnectError::Roots)?;
        rustls_pki_types::ServerName::try_from(server_name.to_string())
            .map_err(|e| ConnectError::Config(format!("{server_name:?} is not a valid server name: {e}")))?;
        self.open_checked(host, port, server_name, trust, limit, alpn).await
    }

    #[cfg(feature = "ech")]
    async fn open_checked(
        &self,
        host: &str,
        port: u16,
        server_name: &str,
        trust: &Trust,
        limit: Duration,
        alpn: &[&[u8]],
    ) -> Result<(RelayStream, Option<SocketAddr>), ConnectError> {
        let target = Target::new(host, port);
        let dial: &dyn Dial = &*self.dial;
        let records: &dyn pod_tls::ech::Records = &*self.records;
        let route = pod_tls::ech::Route { target: &target, server_name, trust, dial, records, limit, alpn };
        pod_tls::ech::open(&self.tls, &route).await.map_err(|e| connect_error(e, limit, &target))
    }

    #[cfg(not(feature = "ech"))]
    async fn open_checked(
        &self,
        host: &str,
        port: u16,
        server_name: &str,
        trust: &Trust,
        limit: Duration,
        alpn: &[&[u8]],
    ) -> Result<(RelayStream, Option<SocketAddr>), ConnectError> {
        let tcp = self.tcp(host, port, limit).await.map_err(ConnectError::Dial)?;
        let peer = tcp.peer;
        let target = Target::new(host, port);
        let failed = |e| connect_error(e, limit, &target);
        if alpn.is_empty() {
            let tls = self.tls.tls_over(tcp.io, server_name, trust, limit).await.map_err(failed)?;
            return Ok((tls, peer));
        }
        // A copy of the kept configuration with this road's protocols: the
        // same verifier and the same cache of sessions.
        let kept = self.tls.config_for(trust).map_err(ConnectError::Roots)?;
        let mut config: rustls::ClientConfig = (*kept).clone();
        config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
        let words = self.tls.words();
        let tls = pod_tls::tls_over(tcp.io, server_name, Arc::new(config), limit, words).await.map_err(failed)?;
        Ok((tls, peer))
    }

    /// A verified TLS handshake for `server_name` over `stream`, a connection
    /// that is open already, within `limit`. rustls's text distinguishes an
    /// unknown issuer from a name mismatch, and an unknown issuer gets what
    /// to do; the kind of a cut is kept beside it.
    pub async fn tls_over<S>(
        &self,
        stream: S,
        server_name: &str,
        trust: &Trust,
        limit: Duration,
    ) -> Result<tokio_rustls::client::TlsStream<S>, ConnectError>
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        // The roots are checked first, so that a roots file that does not load
        // stays a typed `pod-tls` error.
        self.tls.config_for(trust).map_err(ConnectError::Roots)?;
        let target = Target::new(server_name, 0);
        self.tls.tls_over(stream, server_name, trust, limit).await.map_err(|e| connect_error(e, limit, &target))
    }
}

impl From<pod_tls::Error> for crate::error::WsError {
    fn from(e: pod_tls::Error) -> crate::error::WsError {
        match e {
            pod_tls::Error::Bundle { path, why } => crate::error::WsError::Bundle { path, why },
            pod_tls::Error::Config(why) => crate::error::WsError::Config(why),
            other => crate::error::WsError::Config(other.to_string()),
        }
    }
}

/// The failure of a dial as a [`DialError`]: the dialer's own, as
/// `pod-proxy` keeps it in the cause, else one that keeps the words, the
/// stage of a bound and the cut of an error of I/O. The words of the
/// [`DialError`] name the target, so a detail does not start with them.
pub fn dial_error(failure: Failure, target: &Target) -> DialError {
    let cause = std::error::Error::source(&failure);
    if let Some(dial) = cause.and_then(|e| e.downcast_ref::<DialError>()) {
        return dial.clone();
    }
    let kind = failure.io_cause().map(|e| e.kind());
    let leads = [format!("connecting to {target}"), format!("could not connect to {target}")];
    let detail = leads.iter().fold(failure.text(), |text, lead| pod_core::failure::strip_lead(text, lead));
    // A dialer of the caller names the target and its proxy first.
    let (proxy, detail) = match detail.strip_prefix(&format!("{target} through the proxy ")) {
        Some(rest) => rest.split_once(": ").unwrap_or((rest, "")),
        None => ("", detail),
    };
    let (proxy, detail) = (proxy.to_string(), detail.to_string());
    match failure.class {
        Class::Timeout => DialError::Timeout {
            step: format!("the connection to {target}"),
            after: Duration::ZERO,
            stage: failure.stage,
        },
        Class::Usage => DialError::InvalidTarget(failure.text().to_string()),
        Class::Config => DialError::BadProxy(failure.text().to_string()),
        _ if failure.stage == Stage::Dns => {
            // The typed cause of the resolver stays (the kinds of `pod_dns::Unresolved`).
            DialError::Resolve { host: target.host(), detail, cause: failure.into_root().1.map(TypedCause::from) }
        }
        // The proxy broke: its refusal (with no status that is known), its
        // protocol, or no answer.
        Class::Refused if failure.stage == Stage::Proxy => {
            DialError::ProxyRefused { proxy, target: target.to_string(), status: 0, reason: detail, body: None }
        }
        Class::Protocol if failure.stage == Stage::Proxy => DialError::ProxyProtocol { proxy, detail },
        _ if failure.stage == Stage::Proxy => DialError::ProxyUnreachable { proxy, detail },
        _ if proxy.is_empty() => {
            DialError::Connect { target: target.to_string(), detail, cut: kind.map(Cut::of), kind }
        }
        _ => {
            let detail = pod_core::failure::lead(&format!("through the proxy {proxy}"), &detail);
            DialError::Connect { target: target.to_string(), detail, cut: kind.map(Cut::of), kind }
        }
    }
}

/// The failure of a TLS road of `pod-tls` as a [`ConnectError`]: the dial's
/// error as it was, a configuration or a name that cannot be used, the
/// bound of the handshake, or the handshake's words with the cut of its
/// error of I/O.
pub fn connect_error(failure: Failure, limit: Duration, target: &Target) -> ConnectError {
    let cause = std::error::Error::source(&failure);
    let of_tls = matches!(failure.stage, Stage::Tls | Stage::Network);
    let usage = matches!(failure.class, Class::Config | Class::Usage);
    // A failure of the way out, before TLS: the dialer's, or another
    // dialer's at its own stage.
    if cause.is_some_and(|e| e.is::<DialError>()) || (!of_tls && !usage) {
        return ConnectError::Dial(dial_error(failure, target));
    }
    if let Some(strict) = pod_tls::StrictRefused::of(&failure) {
        return ConnectError::EchStrict(strict.clone());
    }
    let kind = cause.and_then(|e| e.downcast_ref::<std::io::Error>()).map(|e| e.kind());
    match (failure.class, kind) {
        (Class::Config | Class::Usage, _) => ConnectError::Config(failure.text().to_string()),
        (Class::Timeout, None) => ConnectError::Timeout { step: "the TLS handshake", after: limit },
        // rustls's own refusal (a certificate, a name, a protocol) says
        // nothing of the path.
        (_, kind) => ConnectError::Tls(TlsFailure {
            why: failure.text().to_string(),
            cut: kind.filter(|k| *k != std::io::ErrorKind::InvalidData).map(Cut::of),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refusal of strict ECH keeps its type: it is no `Tls` failure that
    /// a road in cleartext may pass, and it says its own words.
    #[test]
    fn a_strict_ech_refusal_has_its_own_variant() {
        let words = "a.example: no list; with PODSSH_ECH=strict no plain hello went";
        let strict = pod_tls::StrictRefused::new("a.example", "no list".into(), words.into());
        let error = connect_error(strict.clone().failure(), Duration::from_secs(5), &Target::new("a.example", 443));
        assert_eq!(error, ConnectError::EchStrict(strict));
        assert_eq!(error.to_string(), words);
        assert_eq!(error.stage_and_class(), (Stage::Tls, Class::Refused));
        assert!(!crate::cleartext::tls_failed(&error));
        let plain = Failure::new(Stage::Tls, Class::Unavailable, words);
        let error = connect_error(plain, Duration::from_secs(5), &Target::new("a.example", 443));
        assert!(matches!(error, ConnectError::Tls(_)), "a text is no typed cause: {error:?}");
        assert!(crate::cleartext::tls_failed(&error));
    }

    /// A consumer's dialer that names the target already: the error names
    /// it once (PodUtils/podnet#658).
    #[test]
    fn a_dial_error_names_its_target_once() {
        let target = Target::new("127.0.0.1", 1);
        let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        let text = format!("connecting to 127.0.0.1:1: {refused}");
        let failure = Failure::caused(Stage::Connect, Class::Unavailable, text, refused);
        let said = dial_error(failure, &target).to_string();
        assert_eq!(
            said,
            format!(
                "could not connect to 127.0.0.1:1: {}",
                std::io::Error::from(std::io::ErrorKind::ConnectionRefused)
            )
        );

        let target = Target::new("nowhere.invalid", 443);
        let text = "connecting to nowhere.invalid:443: could not resolve nowhere.invalid: system resolver: no answer";
        let failure = Failure::new(Stage::Dns, Class::Unavailable, text);
        let said = dial_error(failure, &target).to_string();
        assert_eq!(said, "could not resolve nowhere.invalid: system resolver: no answer");

        let failure = Failure::new(Stage::Connect, Class::Unavailable, "could not connect to 127.0.0.1:1: refused");
        let said = dial_error(failure, &Target::new("127.0.0.1", 1)).to_string();
        assert_eq!(said, "could not connect to 127.0.0.1:1: refused");
    }

    /// A refusal of the proxy from a dialer of the consumer, whose cause is
    /// not a `DialError`, keeps the stage Proxy and names the target once
    /// (PodUtils/podnet#707, ask 5).
    #[test]
    fn a_refusal_of_the_proxy_keeps_its_stage() {
        let target = Target::new("x", 443);
        let text = "x:443 through the proxy http://p:1: refused";
        let failure = Failure::caused(Stage::Proxy, Class::Refused, text, std::io::Error::other("refused"));
        let error = connect_error(failure, Duration::from_secs(5), &target);
        assert_eq!(error.stage_and_class(), (Stage::Proxy, Class::Refused));
        let said = error.to_string();
        assert_eq!(said.matches("x:443").count(), 1, "{said}");
        assert_eq!(said, "the proxy http://p:1 refused CONNECT x:443: refused");
        // A proxy that does not answer, and one that breaks its protocol.
        let failure = Failure::new(Stage::Proxy, Class::Unavailable, "x:443 through the proxy http://p:1: no answer");
        let said = dial_error(failure, &target);
        assert_eq!(said.stage_and_class(), (Stage::Proxy, Class::Unavailable));
        assert_eq!(said.to_string(), "could not reach the proxy http://p:1: no answer");
        let failure = Failure::new(Stage::Proxy, Class::Protocol, "not HTTP");
        let said = dial_error(failure, &target);
        assert_eq!(said.stage_and_class(), (Stage::Proxy, Class::Protocol));
        assert_eq!(said.to_string(), "the proxy did not answer as its protocol says: not HTTP");
    }
}
