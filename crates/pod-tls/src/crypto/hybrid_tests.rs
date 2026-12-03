use std::sync::atomic::{AtomicU8, Ordering};

use sha2::{Digest, Sha256};

use super::*;

/// The bytes `from`, `from + 1`, ... in each draw, so that each key of a
/// vector is fixed.
#[derive(Debug)]
struct Stream(AtomicU8);

impl SecureRandom for Stream {
    fn fill(&self, buf: &mut [u8]) -> Result<(), rustls::crypto::GetRandomFailed> {
        for byte in buf {
            *byte = self.0.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The client draws the seed `00..3f` (`d || z`) and the X25519 key
/// `40..5f`; the server draws `m` = `80..9f` and the X25519 key `a0..bf`.
/// Go 1.24 made the client share from the same seed and key
/// (`mlkem.NewDecapsulationKey768`, `ecdh.X25519().NewPrivateKey`), and
/// from this server share it made the same secret (`Decapsulate`, `ECDH`):
/// `tests/go/vectors/main.go`.
const CLIENT_SHARE_SHA256: &str = "d99e4496af749b54ee4a2d270c8057450624ecc5dc0866295ffc504a26134ad4";
const SERVER_SHARE_SHA256: &str = "a23bced9c75a315ea7042ecc48dc65aa84250f876fa70cf8f0e3566abace0008";
const SECRET: &str = concat!(
    "ef91db44b6cd5b2c50f483481a3d6e2a08cc149764fcb8dc568851332da45ed9",
    "b52d6135428972abd805ef1a50a3ecd24feb7bb3c4643b462849a78ac7796e56"
);

fn client() -> Box<dyn ActiveKeyExchange> {
    start_with(&Stream(AtomicU8::new(0))).expect("a client")
}

fn server(client_share: &[u8]) -> Result<CompletedKeyExchange, Error> {
    accept_with(client_share, &Stream(AtomicU8::new(0x80)))
}

#[test]
fn the_hybrid_shares_and_secret_are_the_vectors_of_go() {
    let client = client();
    let share = client.pub_key().to_vec();
    assert_eq!(share.len(), CLIENT_SHARE_LEN);
    let served = server(&share).expect("the server side");
    assert_eq!(served.group, NamedGroup::X25519MLKEM768);
    assert_eq!(served.pub_key.len(), SERVER_SHARE_LEN);
    assert_eq!(sha256(&share), CLIENT_SHARE_SHA256, "the client share");
    assert_eq!(sha256(&served.pub_key), SERVER_SHARE_SHA256, "the server share");
    assert_eq!(hex(served.secret.secret_bytes()), SECRET, "the secret of the server");
    let secret = client.complete(&served.pub_key).expect("the client side");
    assert_eq!(hex(secret.secret_bytes()), SECRET, "the secret of the client");
}

/// A share of another length is an invalid key share, on each side.
#[test]
fn a_hybrid_share_of_another_length_is_refused() {
    let invalid = Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare);
    let share = client().pub_key().to_vec();
    for len in [0, 32, CLIENT_SHARE_LEN - 1, CLIENT_SHARE_LEN + 1] {
        let short: Vec<u8> = share.iter().copied().cycle().take(len).collect();
        assert_eq!(server(&short).err(), Some(invalid.clone()), "a client share of {len} bytes");
    }
    let served = server(&share).expect("the server side").pub_key;
    for len in [32, SERVER_SHARE_LEN - 1, SERVER_SHARE_LEN + 1] {
        let other: Vec<u8> = served.iter().copied().cycle().take(len).collect();
        assert_eq!(client().complete(&other).err(), Some(invalid.clone()), "a server share of {len} bytes");
    }
}

/// An encapsulation key with a coefficient that is not below q (3329)
/// fails the check of FIPS 203, section 7.2: the server refuses it.
#[test]
fn a_hybrid_encapsulation_key_out_of_range_is_refused() {
    let mut share = client().pub_key().to_vec();
    // The first coefficient: the 12 low bits of the first two bytes.
    share[0] = 0xff;
    share[1] |= 0x0f;
    assert_eq!(server(&share).err(), Some(Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare)));
}

/// An X25519 part of a low order gives an all-zero secret: refused in the
/// hybrid share and in the X25519 share alone.
#[test]
fn a_hybrid_share_with_a_low_order_x25519_point_is_refused() {
    let invalid = Some(Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare));
    let mut share = client().pub_key().to_vec();
    share[ENCAPSULATION_KEY_LEN..].fill(0);
    assert_eq!(server(&share).err(), invalid);
    let mut served = server(client().pub_key()).expect("the server side").pub_key;
    served[CIPHERTEXT_LEN..].fill(0);
    assert_eq!(client().complete(&served).err(), invalid);
    assert_eq!(client().complete_hybrid_component(&[0; 32]).err(), invalid);
}

/// The hybrid component is the X25519 key at the end of the share; a
/// server that takes it alone gets the X25519 secret, which is the end of
/// the hybrid secret.
#[test]
fn the_hybrid_component_is_the_x25519_part() {
    let exchange = client();
    let (group, component) = exchange.hybrid_component().expect("a component");
    assert_eq!(group, NamedGroup::X25519);
    assert_eq!(component, &exchange.pub_key()[ENCAPSULATION_KEY_LEN..]);
    // The server's X25519 key of the vector is the last 32 bytes of its share.
    let served = server(exchange.pub_key()).expect("the server side").pub_key;
    let secret = exchange.complete_hybrid_component(&served[CIPHERTEXT_LEN..]).expect("the X25519 secret");
    assert_eq!(hex(secret.secret_bytes()), &SECRET[64..]);
}

#[test]
fn the_hybrid_group_is_for_tls13_alone() {
    assert_eq!(X25519MLKEM768.name(), NamedGroup::X25519MLKEM768);
    assert_eq!(u16::from(X25519MLKEM768.name()), 0x11ec);
    assert!(X25519MLKEM768.usable_for_version(ProtocolVersion::TLSv1_3));
    assert!(!X25519MLKEM768.usable_for_version(ProtocolVersion::TLSv1_2));
    assert_eq!(format!("{X25519MLKEM768:?}"), "X25519MLKEM768");
}

/// Two exchanges of the OS source share no key.
#[test]
fn two_hybrid_exchanges_draw_different_keys() {
    let a = X25519MLKEM768.start().expect("a");
    let b = X25519MLKEM768.start().expect("b");
    assert_ne!(a.pub_key()[..ENCAPSULATION_KEY_LEN], b.pub_key()[..ENCAPSULATION_KEY_LEN]);
    assert_ne!(a.pub_key()[ENCAPSULATION_KEY_LEN..], b.pub_key()[ENCAPSULATION_KEY_LEN..]);
    let served = X25519MLKEM768.start_and_complete(a.pub_key()).expect("the server side");
    let secret = a.complete(&served.pub_key).expect("the client side");
    assert_eq!(secret.secret_bytes(), served.secret.secret_bytes());
}

/// The hybrid group goes first; the other groups keep their order and the
/// suites stay. A provider that has the group already keeps its own, once.
#[test]
fn hybrid_first_puts_the_hybrid_group_first_and_keeps_the_rest() {
    let ring = rustls::crypto::ring::default_provider();
    let suites = ring.cipher_suites.len();
    let names = |p: &CryptoProvider| p.kx_groups.iter().map(|g| g.name()).collect::<Vec<_>>();
    let mut expected = vec![NamedGroup::X25519MLKEM768];
    expected.extend(names(&ring));
    let first = hybrid_first(ring);
    assert_eq!(names(&first), expected);
    assert_eq!(first.cipher_suites.len(), suites);
    let again = hybrid_first(first);
    assert_eq!(names(&again), expected, "no second hybrid group");
    let mut later = rustls::crypto::ring::default_provider();
    later.kx_groups.push(X25519MLKEM768);
    assert_eq!(names(&hybrid_first(later)), expected);
}
