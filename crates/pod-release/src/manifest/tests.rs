//! The manifest `lkl-artifact.json` of the podos release
//! `podos-20261203-ac8389b`, pinned by its line of the signed `SHA256SUMS`,
//! and a manifest of three files made here: each file is checked by its
//! descriptor; a changed byte, a longer or shorter file, a link, a path
//! with `..` and a changed manifest are each refused.

use std::path::{Path, PathBuf};

use pod_testkit::tamper::flip;

use super::*;
use crate::verify::verify_dir;
use crate::{Identity, Roots};

const LKL: &str = "lkl-artifact.json";
const BUILDINFO: &str = "lkl-BUILDINFO.txt";

fn podos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/podos-20261203-ac8389b")
}

fn contents(file: &mut File) -> Vec<u8> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).unwrap();
    bytes
}

/// The release of podos verifies, the manifest takes its pin from the
/// signed `SHA256SUMS`, and the one file of it that the fixtures hold is
/// checked.
#[test]
fn the_manifest_of_a_podos_release_reads_with_the_pin_of_its_sums() {
    let who = Identity::github_branch("PodUtils/podos", "release.yml", "main");
    let checked = verify_dir(&podos(), &who, &Roots::sigstore()).unwrap();
    let pin = checked.verified.sums.get(LKL).unwrap();
    let lkl = load(&podos().join(LKL), &pin).unwrap();
    let hz = lkl.tuning.as_ref().map(|t| t.hz);
    assert_eq!(
        (lkl.kind(), lkl.target.as_str(), lkl.linking, lkl.vcpus_max, hz),
        (Kind::Kernel, "lkl", Linking::Static, Some(1), Some(100))
    );
    assert_eq!(lkl.files.len(), 4);
    assert_eq!(lkl.of_role(Role::Library).map(|e| e.asset.as_str()).collect::<Vec<_>>(), ["lkl-liblkl.a"]);
    assert_eq!(lkl.file("lkl-liblkl.a").map(|e| e.size), Some(20573252));
    let mut opened = lkl.open(&podos(), BUILDINFO).unwrap();
    assert_eq!(contents(&mut opened.file), std::fs::read(podos().join(BUILDINFO)).unwrap());
    // The other files are not in the fixtures.
    assert!(matches!(lkl.open(&podos(), "lkl-config"), Err(Error::NotFound(_))));
    // The pin of another file of the release is refused.
    let other = checked.verified.sums.get(BUILDINFO).unwrap();
    assert!(matches!(load(&podos().join(LKL), &other), Err(Error::Refused(ref why)) if why.contains("pinned")));
}

/// A manifest of three files in `dir`, as podos writes one, with its pin.
fn three(dir: &Path) -> (Vec<u8>, [u8; 32]) {
    let files = [
        ("t-linux", "kernel", &b"a kernel\n"[..]),
        ("t-config", "kconfig", b"CONFIG_HZ=100\n"),
        ("t-BUILDINFO.txt", "buildinfo", b""),
    ];
    let mut list = Vec::new();
    for (name, role, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
        list.push(
            serde_json::json!({"asset": name, "role": role, "size": bytes.len(), "sha256": hex(&crate::sha256(bytes))}),
        );
    }
    let manifest = serde_json::json!({
        "arch": "um", "description": "a test target", "files": list, "linking": "static",
        "release": "7.3.7-podos", "schema": SCHEMA, "target": "t",
        "tuning": {"hz": 100, "tcp_cc": "bbr", "zswap_compressor": "zstd", "zswap_default_on": true},
        "uml": {"default_mode": "ptrace", "mode_line": "UML userspace mode: {mode}, ncpus {ncpus}",
                "modes": ["ptrace", "seccomp"], "seccomp_note": "trusted images only"},
        "vcpus_max": 1
    });
    let bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    let pin = crate::sha256(&bytes);
    (bytes, pin)
}

#[test]
fn each_file_of_a_manifest_of_three_files_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, pin) = three(dir.path());
    let m = read(&bytes, &pin).unwrap();
    for entry in &m.files {
        let mut opened = m.open(dir.path(), &entry.asset).unwrap();
        assert_eq!(contents(&mut opened.file), std::fs::read(dir.path().join(&entry.asset)).unwrap());
    }
    let into = dir.path().join("stage");
    let mut staged = m.stage(dir.path(), "t-linux", &into).unwrap();
    assert_eq!((staged.path.clone(), contents(&mut staged.file)), (into.join("t-linux"), b"a kernel\n".to_vec()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&into), mode(&staged.path)), (0o700, 0o500));
        let config = m.stage(dir.path(), "t-config", &into).unwrap();
        assert_eq!(mode(&config.path), 0o400);
    }
    // A second stage replaces the copy.
    m.stage(dir.path(), "t-linux", &into).unwrap();
    assert!(matches!(m.open(dir.path(), "t-other"), Err(Error::Refused(ref why)) if why.contains("names no")));
}

/// The refusal of `asset` in `dir` by `open` and by `stage`, with `what` in
/// its text; `stage` leaves no copy.
#[track_caller]
fn refused(m: &Manifest, dir: &Path, asset: &str, what: &str) {
    let into = dir.join("stage");
    for got in [m.open(dir, asset).map(|_| ()), m.stage(dir, asset, &into).map(|_| ())] {
        match got {
            Err(Error::Refused(why)) => assert!(why.contains(what), "{why}"),
            other => panic!("{asset}: {other:?}"),
        }
    }
    let left: Vec<_> =
        std::fs::read_dir(&into).map(|d| d.map(|e| e.unwrap().file_name()).collect()).unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_changed_byte_of_a_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, pin) = three(dir.path());
    let m = read(&bytes, &pin).unwrap();
    for at in [0, usize::MAX] {
        flip(&dir.path().join("t-linux"), at);
        refused(&m, dir.path(), "t-linux", "the SHA-256 of t-linux is");
        flip(&dir.path().join("t-linux"), at);
    }
}

#[test]
fn a_longer_or_shorter_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, pin) = three(dir.path());
    let m = read(&bytes, &pin).unwrap();
    std::fs::write(dir.path().join("t-linux"), b"a kernel\nand more").unwrap();
    refused(&m, dir.path(), "t-linux", "has 17 bytes, not the 9 of the manifest");
    std::fs::write(dir.path().join("t-linux"), b"a kern").unwrap();
    refused(&m, dir.path(), "t-linux", "has 6 bytes, not the 9 of the manifest");
    // A file that grows after its size was read: the hash reads at most
    // one byte more than the manifest's size.
    let entry = m.file("t-linux").unwrap();
    std::fs::write(dir.path().join("t-linux"), vec![b'x'; 1 << 20]).unwrap();
    let mut file = File::open(dir.path().join("t-linux")).unwrap();
    let got = stream(&mut file, None, entry);
    assert!(matches!(got, Err(Error::Refused(ref why)) if why.contains("longer than the 9 bytes")), "{got:?}");
    assert_eq!(file.stream_position().unwrap(), 10);
}

#[cfg(unix)]
#[test]
fn a_link_or_a_fifo_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, pin) = three(dir.path());
    let m = read(&bytes, &pin).unwrap();
    std::fs::rename(dir.path().join("t-linux"), dir.path().join("real")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("t-linux")).unwrap();
    refused(&m, dir.path(), "t-linux", "t-linux is a link");
    std::fs::remove_file(dir.path().join("t-linux")).unwrap();
    let path = std::ffi::CString::new(dir.path().join("t-linux").to_str().unwrap()).unwrap();
    // SAFETY: a valid C string of a path in the test's own directory.
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    refused(&m, dir.path(), "t-linux", "is not a regular file");
}

#[test]
fn a_changed_manifest_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, pin) = three(dir.path());
    let mut changed = bytes.clone();
    let at = changed.iter().position(|b| *b == b'9').unwrap();
    changed[at] = b'8';
    let got = read(&changed, &pin);
    assert!(matches!(got, Err(Error::Refused(ref why)) if why.contains("not the pinned")), "{got:?}");
    std::fs::write(dir.path().join("m.json"), &changed).unwrap();
    assert!(matches!(load(&dir.path().join("m.json"), &pin), Err(Error::Refused(_))));
    std::fs::write(dir.path().join("big.json"), vec![b' '; MOST as usize + 1]).unwrap();
    let got = load(&dir.path().join("big.json"), &pin);
    assert!(matches!(got, Err(Error::Refused(ref why)) if why.contains("longer than")), "{got:?}");
}

/// A manifest that the pin holds, and whose rules fail: a path with `..`
/// or `/`, a name twice, another schema, a field that the reader does not
/// know, a SHA-256 of another form, no CPU.
#[test]
fn a_pinned_manifest_that_breaks_a_rule_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, _) = three(dir.path());
    let good: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    type Change = fn(&mut serde_json::Value);
    let changes: [(&str, Change); 9] = [
        ("not a plain file name", |m| m["files"][0]["asset"] = "../t-linux".into()),
        ("not a plain file name", |m| m["files"][0]["asset"] = "..".into()),
        ("not a plain file name", |m| m["files"][0]["asset"] = "a/t-linux".into()),
        ("not a plain file name", |m| m["files"][0]["asset"] = "/etc/passwd".into()),
        ("names t-config twice", |m| m["files"][0]["asset"] = "t-config".into()),
        ("podos-artifact-3", |m| m["schema"] = "podos-artifact-3".into()),
        ("unknown field", |m| m["files"][0]["path"] = "x".into()),
        ("64 lowercase hex", |m| {
            let upper = m["files"][0]["sha256"].as_str().unwrap().to_uppercase();
            m["files"][0]["sha256"] = upper.into();
        }),
        ("no CPU", |m| m["vcpus_max"] = 0.into()),
    ];
    for (what, change) in changes {
        let mut m = good.clone();
        change(&mut m);
        let bytes = serde_json::to_vec(&m).unwrap();
        match read(&bytes, &crate::sha256(&bytes)) {
            Err(Error::Refused(why)) => assert!(why.contains(what), "{what}: {why}"),
            other => panic!("{what}: {other:?}"),
        }
    }
}

mod build;
mod host;
mod roles;
mod schema;
mod set;

#[test]
fn reads_the_uml_smp_manifest_of_linux_7_4() {
    let bytes = include_bytes!("../../tests/fixtures/podos-20261226-54e6f35/uml-smp-artifact.json");
    let pin = crate::sha256(bytes);
    assert_eq!(hex(&pin), "da5bcd61a08295de0b3a296c96a0e84a1c7f94f2778338e047f9e5d3c21deefa");
    let manifest = read(bytes, &pin).unwrap();
    assert_eq!(manifest.kind(), Kind::Kernel);
    let modes = &manifest.boot_requirements.as_ref().unwrap().modes;
    assert_eq!(modes[0].cmdline, ["seccomp=never"]);
    assert_eq!(modes[0].ncpus_max, 1);
    assert_eq!(manifest.file("uml-smp-linux").unwrap().size, 22_810_672);
}
