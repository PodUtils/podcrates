//! The dial of a held link: one WebSocket to the URL of the server, through
//! the caller's way out (its proxy, its CONNECT, its trust of a private
//! CA), with the headers of [`Upgrade`] read again for each upgrade, after
//! the headers that the caller's way gives for the host.

use std::time::Duration;

use pod_core::Failure;
use pod_ws::Trust;
use pod_ws::headers::{Header, Headers, Zeroizing};
use pod_ws::limits::Limits;
use pod_ws::url::{self, Asking, WsUrl};
use pod_ws::way::Way;

use super::upgrade::Upgrade;
use crate::ws_link::Link;

/// How long each step of a dial may take by default.
pub const DIAL_TIMEOUT: Duration = pod_core::backoff::CONNECT_TIMEOUT;

/// What a held link dials, each time.
#[derive(Debug, Clone)]
pub struct WsDial {
    pub url: WsUrl,
    pub way: Way,
    pub trust: Trust,
    /// The headers of each upgrade.
    pub upgrade: Upgrade,
    /// A subprotocol that the upgrade offers, a constant of the caller.
    pub protocol: Option<&'static str>,
    /// The largest frame and message that the session takes in.
    pub limits: Limits,
    /// The bound of each step of a dial.
    pub timeout: Duration,
    /// Whether the headers go on a `ws://` URL too, where each hop reads
    /// them: off by default.
    pub cleartext: bool,
}

impl WsDial {
    /// A dial of `url` through `way`, with the system's trust and no header.
    pub fn new(url: WsUrl, way: Way) -> WsDial {
        WsDial {
            url,
            way,
            trust: Trust::Default,
            upgrade: Upgrade::none(),
            protocol: None,
            limits: Limits::default(),
            timeout: DIAL_TIMEOUT,
            cleartext: false,
        }
    }

    /// The same with the headers of `upgrade`.
    pub fn with_upgrade(mut self, upgrade: Upgrade) -> WsDial {
        self.upgrade = upgrade;
        self
    }

    /// The same with the trust `trust` (a private CA).
    pub fn with_trust(mut self, trust: Trust) -> WsDial {
        self.trust = trust;
        self
    }

    /// A new link to the server: the headers read again, the WebSocket
    /// dialed, the byte stream of its messages. A refusal of the upgrade
    /// (401, 403, 407) is a failure of the class `Refused`; a header that
    /// cannot be read, of the class `Config`.
    pub async fn link(&self) -> Result<Link, Failure> {
        let mut headers: Vec<Header> = Vec::new();
        let host = self.url.host.clone();
        let own = if self.url.tls { self.way.extra(&host) } else { self.way.extra_in_cleartext(&host) };
        for (name, value) in own.map_err(Failure::from)?.iter() {
            headers.push((name, Zeroizing::new(value.to_string())));
        }
        headers.extend(self.upgrade.headers().await?);
        let way = self.way.clone().with_headers(
            Headers::new(move |h| if h == host { headers.clone() } else { Vec::new() }).in_cleartext(self.cleartext),
        );
        let asking = Asking { protocol: self.protocol, limits: self.limits, ..Asking::default() };
        let session =
            url::dial_asking(&self.url, &asking, &way, &self.trust, self.timeout, None).await.map_err(Failure::from)?;
        Ok(Link::start_by(session, Vec::new(), "the server"))
    }
}
