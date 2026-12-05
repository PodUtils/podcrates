//! The Syncthing relay carrier (feature `syncthing`, PodUtils/podnet#819,
//! ask 2): the bytes of a link through a relay of the Syncthing Relay
//! Protocol v1.
//!
//! * The listener joins the relay (`JoinRelayRequest`) over TLS and waits
//!   for invitations; the dialer asks the relay for a session to the device
//!   of the listener (`ConnectRequest`). Both get a `SessionInvitation`
//!   with one key ([`client`]).
//! * Each end opens a plain TCP connection to the session address and
//!   sends the key (`JoinSessionRequest`); after the `Response` of success,
//!   the relay joins the two connections, and the link runs over them.
//! * The TLS of the protocol connection pins the device ID of the relay
//!   (the SHA-256 of its certificate, [`DeviceId`]) and presents the
//!   certificate of the `pod-identity` of this end, whose device ID is the
//!   one that a dialer names ([`pin`]).
//! * The addresses: `relay://HOST:PORT/?id=RELAY_ID[&token=TOKEN]` to
//!   listen, and the same with `&to=DEVICE_ID` to dial (`syncthing://` is
//!   the same). The relays of the service `syncthing-relay` of
//!   `pod-services` give the host, the port and the device ID.
//! * The codec of the messages is [`wire`].
//!
//! The relay sees each byte of the session: put the TLS of a carrier above
//! it, or the end-to-end layer of the consumer. With the feature
//! `syncthing-standin`, [`standin`] is a relay on the loopback for the
//! tests of this crate and of a consumer.

pub mod client;
mod device;
pub mod pin;
#[cfg(feature = "syncthing-standin")]
pub mod standin;
pub mod wire;

use std::sync::Arc;
use std::time::Duration;

use pod_core::Dial;
use pod_identity::Identity;
use rustls::crypto::CryptoProvider;

pub use client::{Client, Invitation, Waiting};
pub use device::{DeviceId, DeviceIdError};

use crate::carrier::{BoxIo, Carrier, CarrierError, CarrierErrorKind, Facts, Listener, Pending};

/// The name of the carrier.
pub const NAME: &str = "syncthing";

/// The port of a relay by default.
pub const PORT: u16 = 22067;

/// The default time limit of a dial through the way out and of a TLS
/// handshake.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The default time limit of one answer of the relay.
pub const MESSAGE_TIMEOUT: Duration = Duration::from_secs(10);

fn err(kind: CarrierErrorKind, text: impl Into<String>) -> CarrierError {
    CarrierError::new(NAME, kind, text)
}

/// A parsed address of the carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    /// The device ID of the relay.
    pub relay: DeviceId,
    /// The device to dial (`&to=`); none to listen.
    pub to: Option<DeviceId>,
    /// The token of a private relay, or empty.
    pub token: String,
}

impl Endpoint {
    /// Parse `relay://HOST[:PORT]/?id=RELAY_ID[&to=DEVICE_ID][&token=TOKEN]`.
    pub fn parse(address: &str) -> Result<Endpoint, CarrierError> {
        let usage = |why: &str| err(CarrierErrorKind::Usage, format!("{address:?}: {why}"));
        let text = address.trim();
        let rest = ["relay://", "syncthing://"]
            .iter()
            .find_map(|scheme| text.strip_prefix(scheme))
            .ok_or_else(|| usage("not relay:// or syncthing://"))?;
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let authority = path.trim_end_matches('/');
        let (host, port) = crate::authority::host_port(authority, PORT).ok_or_else(|| usage("no HOST[:PORT]"))?;
        let (mut relay, mut to, mut token) = (None, None, String::new());
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            match pair.split_once('=').unwrap_or((pair, "")) {
                ("id", v) => relay = Some(v.parse::<DeviceId>().map_err(|e| usage(&e.to_string()))?),
                ("to", v) => to = Some(v.parse::<DeviceId>().map_err(|e| usage(&e.to_string()))?),
                ("token", v) => token = v.to_string(),
                // The pool of Syncthing adds facts of the relay to its URL.
                _ => {}
            }
        }
        let relay = relay.ok_or_else(|| usage("no ?id=RELAY_ID"))?;
        Ok(Endpoint { host, port, relay, to, token })
    }
}

/// The Syncthing relay carrier: the way out, the TLS provider and the
/// identity of this end.
#[derive(Clone)]
pub struct Syncthing {
    way: Arc<dyn Dial>,
    provider: Arc<CryptoProvider>,
    identity: Arc<Identity>,
    /// The time limit of a dial and of a TLS handshake.
    pub connect_timeout: Duration,
    /// The time limit of one answer of the relay.
    pub message_timeout: Duration,
}

impl std::fmt::Debug for Syncthing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Syncthing").field("way", &self.way.label()).field("device", &self.device()).finish()
    }
}

impl Syncthing {
    pub fn new(way: Arc<dyn Dial>, provider: Arc<CryptoProvider>, identity: Arc<Identity>) -> Syncthing {
        Syncthing { way, provider, identity, connect_timeout: CONNECT_TIMEOUT, message_timeout: MESSAGE_TIMEOUT }
    }

    /// The device ID of this end: the one that a dialer names in `&to=`.
    pub fn device(&self) -> DeviceId {
        pin::device_of(&self.identity)
    }

    /// The client of the relay of `endpoint`.
    pub fn client(&self, endpoint: &Endpoint) -> Result<Client<'_>, CarrierError> {
        let tls = pin::client_config(self.provider.clone(), self.identity.clone(), endpoint.relay)
            .map_err(|e| CarrierError::with_source(NAME, CarrierErrorKind::Usage, "the TLS of the relay", e))?;
        Ok(Client {
            way: self.way.as_ref(),
            tls,
            connect_timeout: self.connect_timeout,
            message_timeout: self.message_timeout,
        })
    }
}

impl Carrier for Syncthing {
    fn name(&self) -> &'static str {
        NAME
    }

    /// A TCP stream through the relay: ordered, reliable and duplex, with
    /// no frame of its own. The relay sets the rate.
    fn facts(&self) -> Facts {
        Facts::STREAM
    }

    fn available(&self) -> Result<(), CarrierError> {
        pod_tls::peer::supports(&self.provider).map_err(|e| err(CarrierErrorKind::Unavailable, e))
    }

    /// Ask the relay for a session to the device of `&to=`, and join it.
    fn dial<'a>(&'a self, address: &'a str) -> Pending<'a, BoxIo> {
        Box::pin(async move {
            let endpoint = Endpoint::parse(address)?;
            let to =
                endpoint.to.ok_or_else(|| err(CarrierErrorKind::Usage, format!("{address:?}: no &to=DEVICE_ID")))?;
            let client = self.client(&endpoint)?;
            let invitation = client.invite(&endpoint, to).await?;
            Ok(Box::new(client.join(&invitation).await?) as BoxIo)
        })
    }

    /// Join the relay and wait: each invitation is a peer.
    fn listen<'a>(&'a self, address: &'a str) -> Pending<'a, Box<dyn Listener>> {
        Box::pin(async move {
            let endpoint = Endpoint::parse(address)?;
            let waiting = self.client(&endpoint)?.wait(&endpoint).await?;
            let listener = RelayListener { carrier: self.clone(), endpoint, address: address.to_string(), waiting };
            Ok(Box::new(listener) as Box<dyn Listener>)
        })
    }
}

/// The listener of the syncthing carrier: the protocol connection of a
/// device that waits on a relay.
pub struct RelayListener {
    carrier: Syncthing,
    endpoint: Endpoint,
    address: String,
    waiting: Waiting,
}

impl Listener for RelayListener {
    fn address(&self) -> String {
        self.address.clone()
    }

    /// The session of the next invitation.
    fn accept(&mut self) -> Pending<'_, BoxIo> {
        Box::pin(async move {
            let invitation = self.waiting.next().await?;
            let client = self.carrier.client(&self.endpoint)?;
            Ok(Box::new(client.join(&invitation).await?) as BoxIo)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELAY: &str = "24UXJ6O-TXBJG7C-7G6B5BN-COL2KDQ-PTXGXSH-V56W7DH-BSGAA6U-KLCZPQZ";
    const PEER: &str = "2FTWR4T-SNDRZSR-OTDRRI2-XGB7QDQ-H42HNRE-AIXNRJU-KTIQ6UK-4ZGLAAM";

    #[test]
    fn an_address_gives_its_host_port_relay_peer_and_token() {
        let e = Endpoint::parse(&format!("relay://45.157.177.104:443/?id={RELAY}&to={PEER}&token=t&pingInterval=1m"))
            .unwrap();
        assert_eq!((e.host.as_str(), e.port, e.token.as_str()), ("45.157.177.104", 443, "t"));
        assert_eq!((e.relay.to_string(), e.to.map(|d| d.to_string())), (RELAY.to_string(), Some(PEER.to_string())));
        let e = Endpoint::parse(&format!("syncthing://[::1]/?id={RELAY}")).unwrap();
        assert_eq!((e.host.as_str(), e.port, e.to), ("::1", PORT, None));
        let e = Endpoint::parse(&format!("relay://[::1]:9/?id={RELAY}")).unwrap();
        assert_eq!((e.host.as_str(), e.port), ("::1", 9));
        for bad in [
            format!("tcp://h/?id={RELAY}"),
            "relay://h/".to_string(),
            format!("relay://h/?id={}", &RELAY[1..]),
            format!("relay://h:x/?id={RELAY}"),
            format!("relay://:1/?id={RELAY}"),
        ] {
            assert!(Endpoint::parse(&bad).is_err(), "{bad}");
        }
    }
}
