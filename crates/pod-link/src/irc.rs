//! The IRC carrier (feature `irc`, PodUtils/podnet#819, ask 1): the bytes
//! of a link in frames of `PRIVMSG` to one channel of an IRC server, which
//! relays them to the other end.
//!
//! * Both ends are clients of the server: each one dials it through the
//!   way out of the caller, registers (`NICK`, `USER`), joins the channel
//!   and answers each `PING` ([`session`]).
//! * The address is `[irc://]HOST[:PORT]/CHANNEL[?nick=NICK&stream=ID]`:
//!   port 6667 by default, a `#` before a channel name with none, a random
//!   nick by default, and the stream id 1 by default ([`Endpoint`]). The two
//!   ends give the same channel and stream id.
//! * Each line has at most 512 bytes and carries at most 240 bytes of the
//!   link in base64 ([`wire`]). A gap in the sequence numbers ends the
//!   session with an error.
//! * The listener joins the channel and gives one byte stream; a server
//!   relays only to the members of the channel, so the listener joins
//!   before the dialer sends.
//!
//! The server sees each byte of the link: put the TLS of a carrier above
//! it, or the end-to-end layer of the consumer. With the feature
//! `irc-standin`, [`standin`] is an IRC server on the loopback for the
//! tests of this crate and of a consumer.

mod lines;
pub mod session;
#[cfg(feature = "irc-standin")]
pub mod standin;
pub mod wire;

use std::sync::Arc;
use std::time::Duration;

use pod_core::{Dial, Target};
use tokio::time::Instant;

pub use lines::Lines;
pub use session::Session;

use crate::carrier::{BoxIo, Carrier, CarrierError, CarrierErrorKind, Cost, Facts, Listener, Pending, Rate};

/// The name of the carrier.
pub const NAME: &str = "irc";

/// The port of IRC with no TLS.
pub const PORT: u16 = 6667;

/// The default time limit of a dial through the way out.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The default time limit of the registration and the join.
pub const REGISTER_TIMEOUT: Duration = Duration::from_secs(30);

fn err(kind: CarrierErrorKind, text: impl Into<String>) -> CarrierError {
    CarrierError::new(NAME, kind, text)
}

/// A parsed address of the carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    pub channel: String,
    /// The nick from `?nick=`; none gives a random one.
    pub nick: Option<String>,
    pub stream: u32,
}

impl Endpoint {
    /// Parse `[irc://]HOST[:PORT]/CHANNEL[?nick=NICK&stream=ID]`.
    pub fn parse(address: &str) -> Result<Endpoint, CarrierError> {
        let usage = |why: &str| err(CarrierErrorKind::Usage, format!("{address:?}: {why}"));
        let rest = address.trim();
        let rest = rest.strip_prefix("irc://").unwrap_or(rest);
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, channel) = path.split_once('/').ok_or_else(|| usage("no /CHANNEL"))?;
        let (host, port) = crate::authority::host_port(authority, PORT).ok_or_else(|| usage("no HOST[:PORT]"))?;
        let channel = if channel.starts_with(['#', '&']) { channel.to_string() } else { format!("#{channel}") };
        wire::check_channel(&channel).map_err(|e| usage(&e.to_string()))?;
        let (mut nick, mut stream) = (None, 1u32);
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            match pair.split_once('=').unwrap_or((pair, "")) {
                ("nick", v) => {
                    wire::check_nick(v).map_err(|e| usage(&e.to_string()))?;
                    nick = Some(v.to_string());
                }
                ("stream", v) => stream = v.parse().map_err(|_| usage("the stream id is no number"))?,
                (k, _) => return Err(usage(&format!("the key {k:?} is not nick or stream"))),
            }
        }
        Ok(Endpoint { host, port, channel, nick, stream })
    }

    /// The target of the dial.
    pub fn target(&self) -> Target {
        Target::new(&self.host, self.port)
    }
}

/// A random nick: `pl` and 8 hex digits.
fn random_nick() -> String {
    use pod_core::entropy::{Entropy, OsEntropy};
    let mut raw = [0u8; 4];
    let raw = OsEntropy.fill(&mut raw).map(|()| raw).unwrap_or_else(|_| {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        nanos.subsec_nanos().to_be_bytes()
    });
    format!("pl{:08x}", u32::from_be_bytes(raw))
}

/// The IRC carrier: the way out of its dials and the settings of its
/// sessions.
#[derive(Clone)]
pub struct Irc {
    way: Arc<dyn Dial>,
    /// The time limit of a dial through the way out.
    pub connect_timeout: Duration,
    /// The time limit of the registration and the join.
    pub register_timeout: Duration,
    /// The shortest time between two data lines (zero: no pause).
    pub pace: Duration,
}

impl std::fmt::Debug for Irc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Irc").field("way", &self.way.label()).field("pace", &self.pace).finish_non_exhaustive()
    }
}

impl Irc {
    pub fn new(way: Arc<dyn Dial>) -> Irc {
        Irc { way, connect_timeout: CONNECT_TIMEOUT, register_timeout: REGISTER_TIMEOUT, pace: Duration::ZERO }
    }

    /// The shortest time between two data lines.
    pub fn with_pace(mut self, pace: Duration) -> Irc {
        self.pace = pace;
        self
    }

    /// Dial the server of `address`, register and join: the byte stream of
    /// the session.
    async fn open(&self, address: &str) -> Result<BoxIo, CarrierError> {
        let endpoint = Endpoint::parse(address)?;
        let target = endpoint.target();
        let deadline = Instant::now() + self.connect_timeout;
        let connected = self.way.dial(&target, deadline).await.map_err(|f| {
            let kind = match f.class {
                pod_core::Class::NotFound => CarrierErrorKind::NotFound,
                pod_core::Class::Policy | pod_core::Class::Refused => CarrierErrorKind::Refused,
                _ => CarrierErrorKind::Unavailable,
            };
            err(kind, format!("the dial of {target} through {}: {f}", self.way.label()))
        })?;
        let session = Session {
            nick: endpoint.nick.clone().unwrap_or_else(random_nick),
            channel: endpoint.channel.clone(),
            stream: endpoint.stream,
            pace: self.pace,
            register_timeout: self.register_timeout,
        };
        session::open(connected.io, &session).await
    }
}

impl Carrier for Irc {
    fn name(&self) -> &'static str {
        NAME
    }

    /// Ordered and reliable (TCP to the server, and a gap ends the
    /// session), duplex, with base64 and a line for each 240 bytes: about
    /// 1.5 bytes on the wire for each byte of the link.
    fn facts(&self) -> Facts {
        let bytes_per_second =
            (!self.pace.is_zero()).then(|| (wire::CHUNK as f64 / self.pace.as_secs_f64()).max(1.0) as u64);
        Facts::with_rate(Rate { bytes_per_second, poll_interval: None, cost: Cost::High })
    }

    /// A dial through the way out needs nothing of this host.
    fn available(&self) -> Result<(), CarrierError> {
        Ok(())
    }

    fn dial<'a>(&'a self, address: &'a str) -> Pending<'a, BoxIo> {
        Box::pin(self.open(address))
    }

    /// Join the channel of `address`: the listener gives this one stream.
    fn listen<'a>(&'a self, address: &'a str) -> Pending<'a, Box<dyn Listener>> {
        Box::pin(async move {
            let io = self.open(address).await?;
            Ok(Box::new(IrcListener { address: address.to_string(), io: Some(io) }) as Box<dyn Listener>)
        })
    }
}

/// The listener of the irc carrier: one stream, the session of its join.
pub struct IrcListener {
    address: String,
    io: Option<BoxIo>,
}

impl Listener for IrcListener {
    fn address(&self) -> String {
        self.address.clone()
    }

    /// The stream of the join first; after it, no peer comes.
    fn accept(&mut self) -> Pending<'_, BoxIo> {
        Box::pin(async move {
            match self.io.take() {
                Some(io) => Ok(io),
                None => std::future::pending().await,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_gives_its_host_port_channel_nick_and_stream() {
        let e = Endpoint::parse("irc://irc.example:6697/road?nick=alice&stream=7").unwrap();
        assert_eq!((e.host.as_str(), e.port, e.channel.as_str()), ("irc.example", 6697, "#road"));
        assert_eq!((e.nick.as_deref(), e.stream), (Some("alice"), 7));
        // No percent decoding: the text of the channel is its name.
        assert_eq!(Endpoint::parse("127.0.0.1/%23x").unwrap().channel, "#%23x");
        let e = Endpoint::parse("[::1]/&local").unwrap();
        assert_eq!((e.host.as_str(), e.port, e.channel.as_str(), e.stream), ("::1", PORT, "&local", 1));
        for bad in ["irc.example", "/road", "h:x/road", "h/road?nick=1x", "h/road?stream=x", "h/road?k=v", "::1/road"] {
            assert!(Endpoint::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_random_nick_is_a_valid_nick() {
        let nick = random_nick();
        assert!(wire::check_nick(&nick).is_ok(), "{nick}");
        assert_eq!(nick.len(), 10);
    }
}
