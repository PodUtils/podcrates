//! The client of a relay: the protocol connection over TLS (a request for a
//! session, or the wait for invitations), and the session connection, a
//! plain TCP connection that carries the bytes of the two devices after
//! the join.

use std::net::IpAddr;
use std::time::Duration;

use pod_core::{BoxedIo, Dial, Target};
use rustls::pki_types::ServerName;
use tokio::time::{Instant, timeout};
use tokio_rustls::client::TlsStream;

use super::wire::{self, Message, code};
use super::{DeviceId, Endpoint, NAME, err, pin};
use crate::carrier::{CarrierError, CarrierErrorKind};

/// An invitation to a session: the device at the other end, the key of
/// the join, and the address of the session connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    pub from: Option<DeviceId>,
    pub key: Vec<u8>,
    /// The host of the session connection: the address of the invitation,
    /// or the host of the relay when the invitation gives none.
    pub host: String,
    pub port: u16,
    /// This end is the server of the TLS of the two devices.
    pub server_socket: bool,
}

impl Invitation {
    /// The invitation of a message from the relay of `endpoint`.
    pub fn of(message: Message, endpoint: &Endpoint) -> Result<Invitation, CarrierError> {
        let Message::SessionInvitation { from, key, address, port, server_socket } = message else {
            return Err(refusal(message, "a session invitation"));
        };
        let ip = match address.len() {
            4 => <[u8; 4]>::try_from(address.as_slice()).ok().map(IpAddr::from),
            16 => <[u8; 16]>::try_from(address.as_slice()).ok().map(IpAddr::from),
            _ => None,
        };
        let host = match ip {
            Some(ip) if !ip.is_unspecified() => ip.to_string(),
            _ => endpoint.host.clone(),
        };
        Ok(Invitation { from: DeviceId::from_bytes(&from).ok(), key, host, port, server_socket })
    }
}

/// The error of a message that is not the one that the client waits for.
fn refusal(message: Message, wanted: &str) -> CarrierError {
    match message {
        Message::Response { code: code::NOT_FOUND, message } => {
            err(CarrierErrorKind::NotFound, format!("the relay: {message}"))
        }
        Message::Response { code, message } => {
            err(CarrierErrorKind::Refused, format!("the relay refused ({code}): {message}"))
        }
        Message::RelayFull => err(CarrierErrorKind::Unavailable, "the relay is full"),
        other => err(CarrierErrorKind::Refused, format!("the relay sent {other:?}, not {wanted}")),
    }
}

fn io_err(what: &str, e: std::io::Error) -> CarrierError {
    CarrierError::io(NAME, what.to_string(), e)
}

/// The settings of the client of a relay.
#[derive(Clone)]
pub struct Client<'a> {
    pub way: &'a dyn Dial,
    pub tls: std::sync::Arc<rustls::ClientConfig>,
    pub connect_timeout: Duration,
    pub message_timeout: Duration,
}

impl Client<'_> {
    /// Dial `host:port` through the way out.
    async fn dial(&self, host: &str, port: u16) -> Result<BoxedIo, CarrierError> {
        let target = Target::new(host, port);
        let deadline = Instant::now() + self.connect_timeout;
        let connected = self.way.dial(&target, deadline).await.map_err(|f| {
            let kind = match f.class {
                pod_core::Class::NotFound => CarrierErrorKind::NotFound,
                pod_core::Class::Policy | pod_core::Class::Refused => CarrierErrorKind::Refused,
                _ => CarrierErrorKind::Unavailable,
            };
            err(kind, format!("the dial of {target} through {}: {f}", self.way.label()))
        })?;
        Ok(connected.io)
    }

    /// The protocol connection to the relay of `endpoint`: TLS with the
    /// pinned device ID and the ALPN `bep-relay`.
    pub async fn control(&self, endpoint: &Endpoint) -> Result<TlsStream<BoxedIo>, CarrierError> {
        let io = self.dial(&endpoint.host, endpoint.port).await?;
        let name = match endpoint.host.parse::<IpAddr>() {
            Ok(ip) => ServerName::IpAddress(ip.into()),
            Err(_) => ServerName::try_from(endpoint.host.clone())
                .map_err(|_| err(CarrierErrorKind::Usage, format!("{:?} is no name", endpoint.host)))?,
        };
        let connector = tokio_rustls::TlsConnector::from(self.tls.clone());
        let tls = timeout(self.connect_timeout, connector.connect(name, io))
            .await
            .map_err(|_| err(CarrierErrorKind::Io(std::io::ErrorKind::TimedOut), "the TLS handshake with the relay"))?
            .map_err(|e| {
                CarrierError::with_source(NAME, CarrierErrorKind::Refused, "the TLS handshake with the relay", e)
            })?;
        if tls.get_ref().1.alpn_protocol() != Some(pin::ALPN) {
            return Err(err(CarrierErrorKind::Refused, "the relay did not take the ALPN bep-relay"));
        }
        Ok(tls)
    }

    /// One message, within the time limit of a message.
    async fn read<S: tokio::io::AsyncRead + Unpin>(&self, io: &mut S, what: &str) -> Result<Message, CarrierError> {
        timeout(self.message_timeout, wire::read(io))
            .await
            .map_err(|_| err(CarrierErrorKind::Io(std::io::ErrorKind::TimedOut), format!("no {what} in time")))?
            .map_err(|e| io_err(what, e))
    }

    /// Ask the relay of `endpoint` for a session to the device `to`.
    pub async fn invite(&self, endpoint: &Endpoint, to: DeviceId) -> Result<Invitation, CarrierError> {
        let mut control = self.control(endpoint).await?;
        let request = Message::ConnectRequest { id: to.as_bytes().to_vec() };
        wire::write(&mut control, &request).await.map_err(|e| io_err("the connect request", e))?;
        let answer = self.read(&mut control, "session invitation").await?;
        Invitation::of(answer, endpoint)
    }

    /// Join the relay of `endpoint` as a device that waits for invitations.
    pub async fn wait(&self, endpoint: &Endpoint) -> Result<Waiting, CarrierError> {
        let mut control = self.control(endpoint).await?;
        let request = Message::JoinRelayRequest { token: endpoint.token.clone() };
        wire::write(&mut control, &request).await.map_err(|e| io_err("the join of the relay", e))?;
        match self.read(&mut control, "answer to the join").await? {
            Message::Response { code: code::SUCCESS, .. } => Ok(Waiting { control, endpoint: endpoint.clone() }),
            other => Err(refusal(other, "a success")),
        }
    }

    /// The session connection of `invitation`: the join with its key, then
    /// the bytes of the two devices.
    pub async fn join(&self, invitation: &Invitation) -> Result<BoxedIo, CarrierError> {
        let mut io = self.dial(&invitation.host, invitation.port).await?;
        let request = Message::JoinSessionRequest { key: invitation.key.clone() };
        wire::write(&mut io, &request).await.map_err(|e| io_err("the join of the session", e))?;
        match self.read(&mut io, "answer to the join of the session").await? {
            Message::Response { code: code::SUCCESS, .. } => Ok(io),
            other => Err(refusal(other, "a success")),
        }
    }
}

/// A device that waits on a relay: each invitation comes on the protocol
/// connection, and each `Ping` of the relay gets its `Pong`.
pub struct Waiting {
    control: TlsStream<BoxedIo>,
    endpoint: Endpoint,
}

impl Waiting {
    /// The next invitation.
    pub async fn next(&mut self) -> Result<Invitation, CarrierError> {
        loop {
            match wire::read(&mut self.control).await.map_err(|e| io_err("a message of the relay", e))? {
                Message::Ping => {
                    wire::write(&mut self.control, &Message::Pong).await.map_err(|e| io_err("a pong", e))?;
                }
                Message::Pong => {}
                message => return Invitation::of(message, &self.endpoint),
            }
        }
    }
}
