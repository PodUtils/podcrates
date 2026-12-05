//! Each check of a lease, each class of its refusals, and the read of its
//! file.

use super::*;

/// 2026-12-05, in seconds since the epoch.
const NOW: u64 = 1_796_428_800;
const HOST: &str = "relay.example";
const TARGET: &str = "/connect/example.org/22";

fn issuer() -> Identity {
    Identity::from_seed(&[0x42; 32])
}

fn takes_the_issuer(key: &PublicKey) -> bool {
    *key == issuer().public()
}

fn lease(nonce: u8) -> Zeroizing<String> {
    mint(&issuer(), HOST, TARGET, NOW, 60, [nonce; 16]).unwrap()
}

fn verify(leases: &Leases, text: &str, now: u64) -> Result<Verified, Refused> {
    leases.verify(text, HOST, TARGET, takes_the_issuer, now)
}

/// A lease lets one upgrade in; the same lease again is spent, and another
/// lease of the same fields with a new nonce goes.
#[test]
fn a_lease_goes_once() {
    let leases = Leases::default();
    let verified = verify(&leases, &lease(1), NOW + 1).unwrap();
    assert_eq!((verified.nbf, verified.exp), (NOW, NOW + 60));
    assert_eq!(verify(&leases, &lease(1), NOW + 2), Err(Refused::Spent));
    assert!(verify(&leases, &lease(2), NOW + 2).is_ok());
}

/// The window, with the skew at each end.
#[test]
fn a_lease_goes_inside_its_window_and_the_skew_alone() {
    assert_eq!(verify(&Leases::default(), &lease(1), NOW - SKEW - 1), Err(Refused::Early));
    assert!(verify(&Leases::default(), &lease(1), NOW - SKEW).is_ok());
    assert!(verify(&Leases::default(), &lease(1), NOW + 60 + SKEW - 1).is_ok());
    assert_eq!(verify(&Leases::default(), &lease(1), NOW + 60 + SKEW), Err(Refused::Expired));
}

/// Another host, another path, another issuer and a changed byte are each
/// refused with their class; the audience compares with no case and no
/// last dot.
#[test]
fn each_field_binds_the_lease() {
    let leases = Leases::default();
    let text = lease(1);
    assert_eq!(leases.verify(&text, "other.example", TARGET, takes_the_issuer, NOW), Err(Refused::Audience));
    assert_eq!(leases.verify(&text, HOST, "/connect/example.org/23", takes_the_issuer, NOW), Err(Refused::Target));
    assert_eq!(leases.verify(&text, HOST, TARGET, |_| false, NOW), Err(Refused::Issuer));
    let mut bytes = URL_SAFE_NO_PAD.decode(text.strip_prefix(PREFIX).unwrap()).unwrap();
    let at = MAGIC.len() + 40;
    bytes[at] ^= 1;
    let changed = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(&bytes));
    assert_eq!(verify(&leases, &changed, NOW), Err(Refused::Signature));
    assert!(leases.verify(&text, "Relay.Example.", TARGET, takes_the_issuer, NOW).is_ok());
}

/// A window of more than [`LIFE`] is not made, and one
/// that its issuer signed all the same is refused.
#[test]
fn a_long_window_is_refused() {
    assert_eq!(mint(&issuer(), HOST, TARGET, NOW, LIFE + 1, [1; 16]).unwrap_err(), Refused::Life);
    assert_eq!(mint(&issuer(), HOST, TARGET, NOW, 0, [1; 16]).unwrap_err(), Refused::Life);
    let mut message = Unsigned::new(issuer().public(), HOST, TARGET, NOW, NOW + 60, [1; 16]).unwrap().message;
    message[MAGIC.len() + 40..MAGIC.len() + 48].copy_from_slice(&(NOW + LIFE + 1).to_be_bytes());
    let signed = issuer().sign(&message);
    let long = Unsigned { message }.signed(&signed);
    assert_eq!(verify(&Leases::default(), &long, NOW), Err(Refused::Life));
}

/// Texts that are no lease, each refused as a form, never with a panic.
#[test]
fn a_text_that_is_no_lease_is_a_form() {
    let text = lease(1);
    let bytes = URL_SAFE_NO_PAD.decode(text.strip_prefix(PREFIX).unwrap()).unwrap();
    let encode = |b: &[u8]| format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(b));
    let mut longer = bytes.clone();
    longer.push(0);
    for bad in [
        String::new(),
        "ephm1.1.forward.m".into(),
        format!("{PREFIX}!!"),
        encode(&bytes[..bytes.len() - 1]),
        encode(&longer),
        encode(&bytes[..FIXED + 1]),
        format!("{PREFIX}{}", "A".repeat(8192)),
    ] {
        assert_eq!(Lease::read(&bad).unwrap_err(), Refused::Form, "{bad:.40}");
    }
    for (audience, target) in [("", TARGET), ("a b", TARGET), ("a/b", TARGET), (HOST, "x"), (HOST, "/a?b")] {
        assert!(Unsigned::new(issuer().public(), audience, target, NOW, NOW + 1, [0; 16]).is_err(), "{audience}");
    }
}

/// A full record refuses a new lease and keeps the one it holds.
#[test]
fn a_full_record_refuses_a_new_lease() {
    let leases = Leases::with_limit(1);
    assert!(verify(&leases, &lease(1), NOW).is_ok());
    assert_eq!(verify(&leases, &lease(2), NOW), Err(Refused::Full));
    assert_eq!(verify(&leases, &lease(1), NOW), Err(Refused::Spent));
}

/// No print of a lease or of a refusal shows its text.
#[test]
fn no_print_shows_the_lease() {
    let text = lease(1);
    let read = Lease::read(&text).unwrap();
    let encoded = text.strip_prefix(PREFIX).unwrap();
    for shown in [format!("{read:?}"), Refused::Spent.to_string(), format!("{:?}", Leases::default())] {
        assert!(!shown.contains(&encoded[..16]), "{shown}");
    }
    assert!(read.is_for("RELAY.example"));
}

/// The file of a client: read, cut, checked for the form; a file open to
/// other users and a file that is no lease are refused, with no byte of it.
#[cfg(unix)]
#[test]
fn the_file_of_a_lease_is_read_as_a_key() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-relay-lease").unwrap();
    let path = dir.join("lease");
    std::fs::write(&path, format!("  {}\n", lease(1).as_str())).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(read_file(&path).unwrap().as_str(), lease(1).as_str());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(read_file(&path).unwrap_err().contains("open to other users"));
    std::fs::write(&path, "ephm1.secret-of-the-test.forward.m").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let said = read_file(&path).unwrap_err();
    assert!(said.contains("not a lease") && !said.contains("secret-of-the-test"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}
