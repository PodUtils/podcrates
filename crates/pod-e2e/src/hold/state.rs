//! The state of a session's channel at a node, as the next binary takes it:
//! the keys that the handshake split, the nonces of the next
//! message each way, where each direction stands, the bytes cut short each
//! way, the operator's key, the seed of its tokens of one leg, and by what
//! the session stays when the node's door changes. Its
//! transport comes back from the keys: snow builds none from keys, so a
//! handshake between two keys of this process makes one of the node's side,
//! which then takes the session's keys.

use snow::params::NoiseParams;
use snow::{Builder, HandshakeState, StatelessTransportState};
use zeroize::{Zeroize, Zeroizing};

use crate::{Ask, MAX_WORD, PATTERN, PROLOGUE};
use pod_identity::PublicKey;
use pod_session::handover::wire::{Get, Put, Unreadable};

/// The version of the bytes of a channel that this build writes. It reads
/// [`NO_STAY`] too.
pub const VERSION: u8 = 2;
/// The version whose bytes end before the [`Stay`]: they do not say what let
/// the session in or what it asked, so no question fits it, and it reads as
/// [`Stay::UntilChange`].
pub const NO_STAY: u8 = 1;
/// The most bytes cut short each way: a pipe's room, and a message.
const MAX_CUT: usize = 64 << 20;

/// By what an open session stays when the node's door changes
/// ([`crate::ends::Door`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stay {
    /// While the admission lets the operator's key in for `ask`, which the
    /// session asked.
    Admitted { ask: Ask },
    /// While the node takes the credential that `issuer` signed for the
    /// operator's key, with its serial where it has one
    /// ([`crate::ends::Node::vouched`]).
    Credential { issuer: PublicKey, serial: Option<u64>, ask: Ask },
    /// Nobody knows what let it in: the first change ends it.
    UntilChange,
}

/// A session's channel at a node, between two binaries.
#[derive(Clone, PartialEq, Eq)]
pub struct ChannelState {
    /// The initiator's key, then the responder's.
    pub keys: Zeroizing<[u8; 64]>,
    /// The nonce of the next message out, and of the next one in.
    pub sent: u64,
    pub received: u64,
    pub out_ended: bool,
    pub in_ended: bool,
    /// Bytes from the operator that no whole message took yet.
    pub unread: Vec<u8>,
    /// Bytes of the channel's messages that the layer had not taken yet:
    /// the next binary gives them to the layer first.
    pub to_layer: Vec<u8>,
    /// The operator's key, for the node's lines.
    pub peer: [u8; 32],
    /// Whether the net's documents ride on the channel.
    pub net: bool,
    /// The seed of the session's tokens of one leg, and the first leg of
    /// its window.
    pub lease: Option<([u8; 32], u64)>,
    /// By what the session stays: the next binary asks its own admission.
    pub stay: Stay,
}

impl std::fmt::Debug for ChannelState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ChannelState {{ sent: {}, received: {}, ended: ({}, {}), {} unread, {} to the layer }}",
            self.sent,
            self.received,
            self.out_ended,
            self.in_ended,
            self.unread.len(),
            self.to_layer.len()
        )
    }
}

impl ChannelState {
    pub fn encode(&self) -> Zeroizing<Vec<u8>> {
        let mut put = Put::new();
        put.u8(VERSION);
        put.fixed(&self.keys[..]);
        put.u64(self.sent);
        put.u64(self.received);
        put.bool(self.out_ended);
        put.bool(self.in_ended);
        put.bytes(&self.unread);
        put.bytes(&self.to_layer);
        put.fixed(&self.peer);
        put.bool(self.net);
        match &self.lease {
            Some((seed, low)) => {
                put.bool(true);
                put.fixed(seed);
                put.u64(*low);
            }
            None => put.bool(false),
        }
        match &self.stay {
            Stay::Admitted { ask } => {
                put.u8(ADMITTED);
                put_ask(&mut put, ask);
            }
            Stay::Credential { issuer, serial, ask } => {
                put.u8(CREDENTIAL);
                put.fixed(&issuer.0);
                put.bool(serial.is_some());
                if let Some(serial) = serial {
                    put.u64(*serial);
                }
                put_ask(&mut put, ask);
            }
            Stay::UntilChange => put.u8(UNTIL_CHANGE),
        }
        put.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Result<ChannelState, Unreadable> {
        let mut get = Get::new(bytes);
        let version = get.u8("the channel's version")?;
        if ![NO_STAY, VERSION].contains(&version) {
            return Err(Unreadable(format!(
                "a channel of version {version}, where this binary reads {NO_STAY} and {VERSION}"
            )));
        }
        let keys = Zeroizing::new(get.fixed::<64>("the channel's keys")?);
        let (sent, received) = (get.u64("the nonce out")?, get.u64("the nonce in")?);
        let (out_ended, in_ended) = (get.bool("the end out")?, get.bool("the end in")?);
        let unread = get.bytes("the bytes cut short", MAX_CUT)?.to_vec();
        let to_layer = get.bytes("the bytes for the layer", MAX_CUT)?.to_vec();
        let peer = get.fixed("the operator's key")?;
        let net = get.bool("the net")?;
        let lease = match get.bool("the seed")? {
            true => Some((get.fixed("the seed")?, get.u64("the window")?)),
            false => None,
        };
        let stay = match version {
            NO_STAY => Stay::UntilChange,
            _ => stay_of(&mut get)?,
        };
        get.end("the channel")?;
        Ok(ChannelState { keys, sent, received, out_ended, in_ended, unread, to_layer, peer, net, lease, stay })
    }
}

/// The first byte of each [`Stay`].
const UNTIL_CHANGE: u8 = 0;
const ADMITTED: u8 = 1;
const CREDENTIAL: u8 = 2;

/// An ask, in the word of its proof.
fn put_ask(put: &mut Put, ask: &Ask) {
    let word = ask.word();
    put.bool(word.is_some());
    put.text(word.as_deref().unwrap_or_default());
}

fn ask_of(get: &mut Get<'_>) -> Result<Ask, Unreadable> {
    let named = get.bool("the word of the ask")?;
    let word = get.text("the word of the ask", MAX_WORD)?;
    let ask = Ask::read(named.then_some(word.as_str())).filter(|_| named || word.is_empty());
    ask.ok_or_else(|| Unreadable("the word of the ask names no route and no target".into()))
}

fn stay_of(get: &mut Get<'_>) -> Result<Stay, Unreadable> {
    match get.u8("what the session stays by")? {
        UNTIL_CHANGE => Ok(Stay::UntilChange),
        ADMITTED => Ok(Stay::Admitted { ask: ask_of(get)? }),
        CREDENTIAL => {
            let issuer = PublicKey(get.fixed("the issuer of the credential")?);
            let serial = match get.bool("whether the credential has a serial")? {
                true => Some(get.u64("the serial of the credential")?),
                false => None,
            };
            Ok(Stay::Credential { issuer, serial, ask: ask_of(get)? })
        }
        other => Err(Unreadable(format!("a session that stays by {other}, which this binary does not know"))),
    }
}

/// The keys that a finished handshake splits into, the initiator's first.
pub fn split(state: &mut HandshakeState) -> Zeroizing<[u8; 64]> {
    let (mut initiator, mut responder) = state.dangerously_get_raw_split();
    let mut keys = Zeroizing::new([0u8; 64]);
    keys[..32].copy_from_slice(&initiator);
    keys[32..].copy_from_slice(&responder);
    initiator.zeroize();
    responder.zeroize();
    keys
}

/// A transport of the responder's side, a node's, that seals and opens with
/// `keys`, as the one of the session's handshake did.
pub fn transport_of(keys: &[u8; 64]) -> Result<StatelessTransportState, String> {
    let noise = |e: snow::Error| format!("the channel's transport: {e}");
    let params: NoiseParams = PATTERN.parse().map_err(noise)?;
    let mut initiator = throwaway(&params, true).map_err(noise)?;
    let mut responder = throwaway(&params, false).map_err(noise)?;
    let (mut message, mut payload) = (vec![0u8; 1024], vec![0u8; 1024]);
    // `-> e`, `<- e, ee, s, es`, `-> s, se`, with nothing in them.
    for initiator_writes in [true, false, true] {
        let (from, to) = match initiator_writes {
            true => (&mut initiator, &mut responder),
            false => (&mut responder, &mut initiator),
        };
        let n = from.write_message(&[], &mut message).map_err(noise)?;
        to.read_message(&message[..n], &mut payload).map_err(noise)?;
    }
    let mut transport = responder.into_stateless_transport_mode().map_err(noise)?;
    let mut ours = [[0u8; 32]; 2];
    ours[0].copy_from_slice(&keys[..32]);
    ours[1].copy_from_slice(&keys[32..]);
    transport.rekey_manually(Some(&ours[0]), Some(&ours[1]));
    ours.zeroize();
    Ok(transport)
}

/// One side of a handshake with a key of its own, drawn now.
fn throwaway(params: &NoiseParams, initiator: bool) -> Result<HandshakeState, snow::Error> {
    let pair = Builder::new(params.clone()).generate_keypair()?;
    let builder = Builder::new(params.clone()).local_private_key(&pair.private)?.prologue(PROLOGUE)?;
    match initiator {
        true => builder.build_initiator(),
        false => builder.build_responder(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issued(ask: Ask) -> Stay {
        Stay::Credential { issuer: PublicKey([6; 32]), serial: Some(7), ask }
    }

    fn state() -> ChannelState {
        ChannelState {
            keys: Zeroizing::new([5u8; 64]),
            sent: 41,
            received: 17,
            out_ended: false,
            in_ended: true,
            unread: vec![0, 9, 1, 2],
            to_layer: vec![7; 300],
            peer: [8u8; 32],
            net: true,
            lease: Some(([4u8; 32], 6)),
            stay: issued(Ask::Route("web".into())),
        }
    }

    #[test]
    fn a_channel_comes_back_whole_and_another_version_is_refused() {
        let bytes = state().encode();
        assert_eq!(ChannelState::decode(&bytes).unwrap(), state());
        let mut other = bytes.to_vec();
        other[0] = VERSION + 1;
        assert!(ChannelState::decode(&other).unwrap_err().0.contains("version"));
        assert!(ChannelState::decode(&bytes[..bytes.len() - 2]).is_err());
    }

    #[test]
    fn a_channel_keeps_by_what_its_session_stays() {
        let exit = Ask::Exit { host: "2606:4700::1111".into(), port: 443 };
        let asks = [Ask::Target, Ask::Route("db.main".into()), exit];
        let stays = asks.into_iter().flat_map(|ask| [issued(ask.clone()), Stay::Admitted { ask }]);
        let bearer = Stay::Credential { issuer: PublicKey([6; 32]), serial: None, ask: Ask::Target };
        for stay in stays.chain([bearer, Stay::UntilChange]) {
            let kept = ChannelState { stay, ..state() };
            assert_eq!(ChannelState::decode(&kept.encode()).unwrap().stay, kept.stay);
        }
        // A word of no form, as long as the route that it replaces.
        let mut bytes = state().encode().to_vec();
        let at = bytes.len() - 3;
        bytes[at..].copy_from_slice(b"a/b");
        assert!(ChannelState::decode(&bytes).unwrap_err().0.contains("the ask"));
        let mut bytes = ChannelState { stay: Stay::UntilChange, ..state() }.encode().to_vec();
        *bytes.last_mut().unwrap() = CREDENTIAL + 1;
        assert!(ChannelState::decode(&bytes).unwrap_err().0.contains("stays by 3"));
    }

    /// The bytes of version 1 are those of version 2 up to the [`Stay`].
    #[test]
    fn a_channel_of_version_1_stays_until_a_change() {
        let mut bytes = ChannelState { stay: Stay::UntilChange, ..state() }.encode().to_vec();
        bytes[0] = NO_STAY;
        assert_eq!(bytes.pop(), Some(UNTIL_CHANGE), "the stay comes last");
        let read = ChannelState::decode(&bytes).unwrap();
        assert_eq!(read, ChannelState { stay: Stay::UntilChange, ..state() });
        bytes.push(0);
        assert!(ChannelState::decode(&bytes).is_err(), "bytes past the end of version 1");
    }

    /// A message that the session's handshake sealed opens with the
    /// transport that the keys made, and the other way.
    #[test]
    fn the_transport_from_the_keys_is_the_session_s() {
        let params: NoiseParams = PATTERN.parse().unwrap();
        let mut operator = throwaway(&params, true).unwrap();
        let mut node = throwaway(&params, false).unwrap();
        let (mut message, mut payload) = (vec![0u8; 1024], vec![0u8; 1024]);
        let n = operator.write_message(&[], &mut message).unwrap();
        node.read_message(&message[..n], &mut payload).unwrap();
        let n = node.write_message(&[], &mut message).unwrap();
        operator.read_message(&message[..n], &mut payload).unwrap();
        let n = operator.write_message(&[], &mut message).unwrap();
        node.read_message(&message[..n], &mut payload).unwrap();
        let split_keys = split(&mut node);
        let operator = operator.into_stateless_transport_mode().unwrap();
        let restored = transport_of(&split_keys).unwrap();
        let (mut sealed, mut plain) = (vec![0u8; 64], vec![0u8; 64]);
        let n = operator.write_message(3, b"to the node", &mut sealed).unwrap();
        let k = restored.read_message(3, &sealed[..n], &mut plain).unwrap();
        assert_eq!(&plain[..k], b"to the node");
        let n = restored.write_message(9, b"to the operator", &mut sealed).unwrap();
        let k = operator.read_message(9, &sealed[..n], &mut plain).unwrap();
        assert_eq!(&plain[..k], b"to the operator");
        // Another nonce does not open.
        assert!(operator.read_message(10, &sealed[..n], &mut plain).is_err());
    }
}
