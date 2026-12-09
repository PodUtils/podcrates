//! The keys and the signatures of a fixed seed, as the first release of the
//! Ed25519 library made them: a change of the library must keep each byte.

use pod_identity::{Identity, PublicKey};

const SEED: [u8; 32] = [7; 32];
const PUBLIC: &str = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c";
const DH_PUBLIC: &str = "de24c816e7b8b15205b6a5a9161a3b0ef6aab22b68548c5eb58aa0111d2bdb30";
const BINDING: &str = "430552be28eaf2ddd08ad9aa30535f595b97b7dd5244cb92eea19ce7fcd6a9c1739ac7f5593db4a60c4891a4674007d8b602af432d731543b5664c91499cc702";
const MESSAGE: &[u8] = b"pod-identity vector";
const SIGNATURE: &str = "d22c3c1872009dcf90037b3078993571e23c0cdd6a7568bff09098ebb741f94e5a9dbaa2d608c24be2061fc15a1470f6ca0fa4496561e5299190b739fe5e6c06";

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn a_fixed_seed_gives_fixed_keys_and_signatures() {
    let id = Identity::from_seed(&SEED);
    assert_eq!(id.public().hex(), PUBLIC);
    assert_eq!(hex(id.dh_public()), DH_PUBLIC);
    assert_eq!(hex(id.binding()), BINDING);
    assert_eq!(hex(&id.sign(MESSAGE)), SIGNATURE);
}

#[test]
fn the_fixed_signatures_verify() {
    let key = PublicKey::parse(PUBLIC).unwrap();
    let signature: [u8; 64] = decode(SIGNATURE).try_into().unwrap();
    assert!(key.verifies(MESSAGE, &signature));
    assert!(!key.verifies(b"another message", &signature));
    let dh: [u8; 32] = decode(DH_PUBLIC).try_into().unwrap();
    let binding: [u8; 64] = decode(BINDING).try_into().unwrap();
    assert!(key.signed(&dh, &binding));
}

fn decode(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
