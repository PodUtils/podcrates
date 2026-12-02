//! A key file of the crate in two tools of other parties against swtpm
//! (T-1340): go-tpm-keyfiles (a small Go program, `tests/gokeyfile`, at a
//! pinned commit) and the OpenSSL provider tpm2-openssl. Each key that the
//! crate makes has a policy and no `userWithAuth`, so a tool signs with it
//! only when it runs the policy:
//!
//! - go-tpm-keyfiles reads each key file of the crate and loads it; its
//!   signer runs no policy, so the program runs the statements of the
//!   file as the draft says. It runs `TPM2_PolicyPCR` and not
//!   `TPM2_PolicyAuthorize`.
//! - tpm2-openssl reads no key file with a policy: its `TSSPRIVKEY` has no
//!   field `[1]`, and it signs with a password session alone. It loads a
//!   key of the crate with no policy in the file, and the crate loads a key
//!   file of tpm2-openssl.
//!
//! `POD_TPM_TEST_KEYFILES_BIN` names the Go program; `openssl` on the path
//! with the provider `tpm2` is the other. `POD_TPM_TEST_KEYFILES=required`
//! and `POD_TPM_TEST_OPENSSL=required` make a skip a failure
//! (`scripts/ci/tpm-tests.sh`).
#![cfg(all(feature = "device", unix))]

mod common;
mod sim;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::fake::Bytes;
use common::proof::{digest, measure, seven, signed_now};
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use p256::ecdsa::{Signature, VerifyingKey};
use pod_tpm::flow::{self, pcr, sign};
use pod_tpm::public::NULL_SIGNATURE;
use pod_tpm::transport::{Limits, Socket};
use pod_tpm::wire::RH_OWNER;
use pod_tpm::{Authorize, KeyFile, Policy, Statement};

/// swtpm for the test `tag`, or a return when this host has none.
macro_rules! swtpm {
    ($tag:expr) => {
        match sim::swtpm($tag) {
            Some(started) => started,
            None => return,
        }
    };
}

/// A new transport to the swtpm of `sim`, after a tool closed its own.
fn again(sim: &sim::Simulator) -> Socket {
    Socket::connect_unix(&sim.socket(), Limits::default()).unwrap()
}

/// True when `point` (0x04, X, Y) signed `data`, by `p256`.
fn verifies(point: &[u8], data: &[u8], signature: &[u8]) -> bool {
    let key = VerifyingKey::from_sec1_bytes(point).unwrap();
    let Ok(signature) = Signature::from_slice(signature).or_else(|_| Signature::from_der(signature)) else {
        return false;
    };
    key.verify_prehash(&digest(data), &signature).is_ok()
}

/// A key sealed to PCR 7 by the crate, its file written to `dir`.
fn sealed_key(tpm: &mut Socket, dir: &Path) -> (KeyFile, PathBuf) {
    measure(tpm, b"Secure Boot: on, the vendor's keys");
    let policy = Policy::new(vec![pcr::policy_pcr_now(tpm, &seven()).unwrap()]);
    let (file, _) = flow::create_signing(tpm, &mut Bytes(1), RH_OWNER, &policy).unwrap();
    let path = dir.join("sealed.pem");
    std::fs::write(&path, file.to_pem().unwrap()).unwrap();
    (file, path)
}

/// The text of the failure of a tool: its status and its stderr.
fn said(out: &Output) -> String {
    format!("{}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim())
}

/// The Go program of go-tpm-keyfiles signs the SHA-256 of `data` with
/// the key file `key` on the swtpm at `socket`.
fn go_sign(program: &Path, socket: &Path, key: &Path, data: &[u8]) -> Output {
    let hex: String = digest(data).iter().map(|b| format!("{b:02x}")).collect();
    Command::new(program).arg(socket).arg(key).arg(hex).output().expect("the Go program runs")
}

/// A key sealed to PCR 7 by the crate loads in go-tpm-keyfiles and signs
/// under its PolicyPCR; after `TPM2_PCR_Extend` it is refused. A key under
/// signed policies reads, and the program says that it does not run
/// `TPM2_PolicyAuthorize`.
#[test]
fn a_key_file_of_the_crate_signs_in_go_tpm_keyfiles() {
    let Some(program) = sim::found("POD_TPM_TEST_KEYFILES", "gokeyfile") else { return };
    let (sim, mut tpm) = swtpm!("gokeyfile");
    let dir = sim.socket().with_file_name("files");
    std::fs::create_dir_all(&dir).unwrap();
    let (file, key) = sealed_key(&mut tpm, &dir);
    let point = flow::public_point(&file).unwrap();
    drop(tpm);
    let out = go_sign(&program, &sim.socket(), &key, b"a login");
    assert!(out.status.success(), "{}", said(&out));
    let hex = String::from_utf8(out.stdout).unwrap();
    let signature = common::unhex(hex.trim());
    assert!(verifies(&point, b"a login", &signature), "the signature does not verify: {hex}");
    assert!(!verifies(&point, b"another login", &signature));
    println!("swtpm: go-tpm-keyfiles loaded a key file of the crate, ran its PolicyPCR and signed; p256 verified it");
    let mut tpm = again(&sim);
    measure(&mut tpm, b"Secure Boot: off");
    drop(tpm);
    let out = go_sign(&program, &sim.socket(), &key, b"a login");
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    // TPM_RC_VALUE of parameter 1: the PCRs hold other values.
    assert!(said(&out).contains("the statement 0x17f: response code 0x1c4"), "{}", said(&out));
    println!("swtpm: after PCR_Extend of PCR 7 go-tpm-keyfiles was refused");
    let mut tpm = again(&sim);
    let (policy_key, public) = common::proof::policy_key(0x42);
    let head =
        Authorize { public: public.clone(), policy_ref: b"podssh-1".to_vec(), signature: NULL_SIGNATURE.to_vec() };
    let own = Policy::new(vec![Statement::authorize(&head).unwrap()]);
    let (file, _) = flow::create_signing(&mut tpm, &mut Bytes(1), RH_OWNER, &own).unwrap();
    let file = sign::add_signed_policy(&file, signed_now(&mut tpm, &policy_key, &public, "first boot")).unwrap();
    drop(tpm);
    let signed = dir.join("signed.pem");
    std::fs::write(&signed, file.to_pem().unwrap()).unwrap();
    let out = go_sign(&program, &sim.socket(), &signed, b"a login");
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(said(&out).contains("the statement 0x16a"), "{}", said(&out));
    println!(
        "swtpm: go-tpm-keyfiles read a key under signed policies; it runs no TPM2_PolicyAuthorize, so no signature"
    );
}

/// `openssl` with the provider tpm2 on the swtpm at `socket`.
fn openssl(socket: &Path, args: &[&str]) -> Output {
    Command::new("openssl")
        .args(args)
        .env("TPM2OPENSSL_TCTI", format!("swtpm:path={}", socket.display()))
        .output()
        .expect("openssl runs")
}

/// The point of the public key of the key file `key`, by tpm2-openssl:
/// the last 65 bytes of its SubjectPublicKeyInfo of P-256.
fn openssl_point(socket: &Path, key: &Path) -> Result<Vec<u8>, String> {
    let key = key.to_str().unwrap();
    let out = openssl(
        socket,
        &["pkey", "-provider", "tpm2", "-provider", "default", "-in", key, "-pubout", "-outform", "DER"],
    );
    match out.status.success() {
        true if out.stdout.len() > 65 => Ok(out.stdout[out.stdout.len() - 65..].to_vec()),
        _ => Err(said(&out)),
    }
}

/// tpm2-openssl signs the SHA-256 of `data` with the key file `key`.
fn openssl_sign(socket: &Path, key: &Path, data: &Path) -> Result<Vec<u8>, String> {
    let (key, data) = (key.to_str().unwrap(), data.to_str().unwrap());
    let args = ["pkeyutl", "-provider", "tpm2", "-provider", "default", "-sign", "-rawin", "-digest", "sha256"];
    let out = openssl(socket, &[&args[..], &["-inkey", key, "-in", data]].concat());
    if out.status.success() { Ok(out.stdout) } else { Err(said(&out)) }
}

/// True when `openssl` has the provider tpm2 that reaches the swtpm at
/// `socket`; else the line of the skip, and a failure under
/// `POD_TPM_TEST_OPENSSL=required`.
fn has_tpm2_openssl(socket: &Path) -> bool {
    let out = Command::new("openssl")
        .args(["list", "-providers", "-provider", "tpm2"])
        .env("TPM2OPENSSL_TCTI", format!("swtpm:path={}", socket.display()))
        .output();
    let ok = out.as_ref().is_ok_and(|o| o.status.success());
    if !ok {
        let why = "this host has no openssl with the provider tpm2 (tpm2-openssl and the swtpm TCTI of tpm2-tss)";
        let required = std::env::var("POD_TPM_TEST_OPENSSL").is_ok_and(|v| v == "required");
        assert!(!required, "POD_TPM_TEST_OPENSSL=required: {why}: {:?}", out.map(|o| said(&o)));
        pod_testkit::host::skip_line(why);
    }
    ok
}

/// tpm2-openssl does not read a key file of the crate with a policy; with
/// the policy left out of the file it loads the key and gives the crate's
/// point, and the TPM refuses its password session on the key. The crate
/// reads and loads a key file of tpm2-openssl, and `p256` verifies the
/// signature of tpm2-openssl with the point of the crate.
#[test]
fn key_files_of_the_crate_and_of_tpm2_openssl_cross() {
    let (sim, mut tpm) = swtpm!("openssl");
    let socket = sim.socket();
    let dir = socket.with_file_name("files");
    std::fs::create_dir_all(&dir).unwrap();
    let (file, sealed) = sealed_key(&mut tpm, &dir);
    let point = flow::public_point(&file).unwrap();
    drop(tpm);
    if !has_tpm2_openssl(&socket) {
        return;
    }
    let refused = openssl_point(&socket, &sealed).unwrap_err();
    // Its decoder of TSSPRIVKEY stops at the field [1].
    assert!(refused.contains("Could not read key"), "{refused}");
    println!("swtpm: tpm2-openssl did not read a key file of the crate with a policy");
    let mut bare = file.clone();
    bare.policy = Policy::new(vec![]);
    let bare_path = dir.join("bare.pem");
    std::fs::write(&bare_path, bare.to_pem().unwrap()).unwrap();
    assert_eq!(openssl_point(&socket, &bare_path).unwrap(), point);
    let data = dir.join("data");
    std::fs::write(&data, b"a login").unwrap();
    // TPM_RC_AUTH_UNAVAILABLE: a password session on a key of a policy.
    let why = openssl_sign(&socket, &bare_path, &data).unwrap_err();
    assert!(why.contains("authValue or authPolicy is not available"), "{why}");
    println!("swtpm: tpm2-openssl loaded a key of the crate with no policy in its file; the TPM refused its password");
    let made = dir.join("made.pem");
    let args = ["genpkey", "-provider", "tpm2", "-algorithm", "EC", "-pkeyopt", "group:P-256", "-out"];
    let out = openssl(&socket, &[&args[..], &[made.to_str().unwrap()]].concat());
    assert!(out.status.success(), "{}", said(&out));
    let theirs = KeyFile::from_pem(&std::fs::read_to_string(&made).unwrap()).unwrap();
    let point = flow::public_point(&theirs).unwrap();
    assert_eq!(openssl_point(&socket, &made).unwrap(), point);
    let mut tpm = again(&sim);
    flow::load(&mut tpm, &theirs).unwrap().finish().unwrap();
    drop(tpm);
    let signature = openssl_sign(&socket, &made, &data).unwrap();
    assert!(verifies(&point, b"a login", &signature), "the signature of tpm2-openssl does not verify");
    println!("swtpm: the crate read and loaded a key file of tpm2-openssl, and p256 verified its signature");
}
