//! The static erofs-utils of PodUtils/static-pkgs (PodUtils/podvm#668): the
//! pin of `static-pkgs-erofs-utils`, and a run of `mkfs.erofs --tar=f` on a
//! tar stream with the records that the machine tier needs.
//!
//! The run needs the three tools of the pin in the directory that
//! `POD_EROFS_DIR` names, each as the bare asset of the release
//! (`mkfs.erofs-ARCH-Linux-full`). The test checks the SHA-256 of each file
//! against the pin before it runs the file; with no variable it prints a
//! note and passes.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use pod_services::Service;

const RELEASE: &str = "erofs-utils-1.9.4.2";

fn service() -> &'static Service {
    pod_services::get("static-pkgs-erofs-utils").expect("no service static-pkgs-erofs-utils")
}

fn is_sha256(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The six bare assets and two archives of the pin: endpoint, file, SHA-256, length.
const PINS: [(&str, &str, &str, i64); 8] = [
    (
        "mkfs-erofs-x86-64",
        "mkfs.erofs-x86_64-Linux-full",
        "42a0ac1c6293809e027451765ae62689a2a80eaffba45a7777e1e83b19398610",
        1_485_264,
    ),
    (
        "mkfs-erofs-aarch64",
        "mkfs.erofs-aarch64-Linux-full",
        "f87733a352e2a1fab0734ce26efc4cd40521fd4de7946357fe213e5b92ca79e2",
        1_513_440,
    ),
    (
        "fsck-erofs-x86-64",
        "fsck.erofs-x86_64-Linux-full",
        "e8a8bcb22728a64fe47d08867ff112d1e9242d3a2d261634366ea20046548ba2",
        1_359_440,
    ),
    (
        "fsck-erofs-aarch64",
        "fsck.erofs-aarch64-Linux-full",
        "3edfac7feb782af932f1d88bb3ed1675bfd0ed8e2079fb6b56dd6e393e9f0661",
        1_379_584,
    ),
    (
        "dump-erofs-x86-64",
        "dump.erofs-x86_64-Linux-full",
        "1bd48c9e2da324f70d8b4313d9bdb0990b988d7314b9876f9d155c56d69e9606",
        1_359_264,
    ),
    (
        "dump-erofs-aarch64",
        "dump.erofs-aarch64-Linux-full",
        "60ee5f298ebc00735829e4010a7e01dacee5a7d8c076f7cc0f03f5831e28a1e4",
        1_379_360,
    ),
    (
        "erofs-utils-amd64",
        "erofs-utils-1.9.4.2-linux-amd64.tar.gz",
        "e0f1a79cf0adc59d3c6bb6493927d37695971bba665a50b8fe4e884f4fea1e52",
        1_905_835,
    ),
    (
        "erofs-utils-arm64",
        "erofs-utils-1.9.4.2-linux-arm64.tar.gz",
        "3e94b7d71556668f7ea41e6f35f7482dd4ba031d49ba8740dbe35f3641799ea2",
        2_107_740,
    ),
];

/// Each endpoint is one asset of the release, with its SHA-256 and length
/// from the signed `SHA256SUMS`, and a watch that follows the asset.
#[test]
fn the_static_erofs_utils_is_1_9_4_2_for_each_host() {
    let s = service();
    assert_eq!(s.party(), "PodUtils");
    assert_eq!(s.text("version"), Some("1.9.4"));
    assert_eq!(s.text("release"), Some(RELEASE));
    assert_eq!(s.endpoints().len(), PINS.len());
    for (name, file, sha, bytes) in PINS {
        let path = format!("/PodUtils/static-pkgs/releases/download/{RELEASE}/{file}");
        assert_eq!(s.endpoint(name).unwrap().path(), Some(path.as_str()), "{name}");
        assert_eq!(s.text(&format!("{name}-sha256")), Some(sha), "{name}");
        assert!(is_sha256(sha));
        assert_eq!(s.int(&format!("{name}-bytes")), Some(bytes), "{name}");
        let watched = s.watches().iter().any(|w| w.arg("endpoint").and_then(|v| v.as_text()) == Some(name));
        assert!(watched, "{name} has no watch");
    }
}

/// One tar entry: a ustar header, the pax records of `pax` before it, and the data.
struct Entry<'a> {
    name: &'a str,
    kind: u8,
    mode: u32,
    uid: u32,
    gid: u32,
    mtime: u32,
    link: &'a str,
    pax: Vec<(&'a str, Vec<u8>)>,
    data: &'a [u8],
}

impl<'a> Entry<'a> {
    fn new(name: &'a str, kind: u8, mode: u32) -> Self {
        Entry { name, kind, mode, uid: 1000, gid: 2000, mtime: 1000, link: "", pax: Vec::new(), data: b"" }
    }

    fn write(&self, out: &mut Vec<u8>) {
        if !self.pax.is_empty() {
            let mut records = Vec::new();
            for (key, value) in &self.pax {
                let body_len = key.len() + value.len() + 3; // " ", "=" and "\n"
                let mut len = body_len + 1;
                while len.to_string().len() + body_len != len {
                    len = len.to_string().len() + body_len;
                }
                records.extend_from_slice(format!("{len} {key}=").as_bytes());
                records.extend_from_slice(value);
                records.push(b'\n');
            }
            let mut header = Entry::new("pax", b'x', 0o644);
            header.data = &records;
            header.write_plain(out);
        }
        self.write_plain(out);
    }

    fn write_plain(&self, out: &mut Vec<u8>) {
        let mut h = [0u8; 512];
        let mut put = |at: usize, text: &[u8]| h[at..at + text.len()].copy_from_slice(text);
        put(0, self.name.as_bytes());
        put(100, format!("{:07o}\0", self.mode).as_bytes());
        put(108, format!("{:07o}\0", self.uid).as_bytes());
        put(116, format!("{:07o}\0", self.gid).as_bytes());
        put(124, format!("{:011o}\0", self.data.len()).as_bytes());
        put(136, format!("{:011o}\0", self.mtime).as_bytes());
        put(148, b"        ");
        put(156, &[self.kind]);
        put(157, self.link.as_bytes());
        put(257, b"ustar\x0000");
        let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(self.data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
}

/// The access ACL of the fixture: user::rw-, user:1000:r--, group::r--, mask::r--, other::r--.
const ACL: [u8; 28] =
    [2, 0, 0, 0, 1, 0, 6, 0, 255, 255, 255, 255, 2, 0, 4, 0, 232, 3, 0, 0, 4, 0, 4, 0, 255, 255, 255, 255];
const ACL_TAIL: [u8; 16] = [16, 0, 4, 0, 255, 255, 255, 255, 32, 0, 4, 0, 255, 255, 255, 255];
/// A file capability of version 3 (revision byte 1, no root id).
const CAPABILITY: [u8; 20] = [0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// The tar stream of podvm's experiment 478: late metadata of a directory,
/// numeric ids, a setuid mode, a hard link, a symbolic link and three xattrs.
fn fixture() -> Vec<u8> {
    let acl = [&ACL[..], &ACL_TAIL[..]].concat();
    let mut out = Vec::new();
    let mut dir = Entry::new("d/", b'5', 0o750);
    dir.mtime = 5;
    dir.write(&mut out);
    let mut file = Entry::new("d/f", b'0', 0o644);
    file.data = b"hello\n";
    file.pax = vec![
        ("SCHILY.xattr.user.marker", b"m1-marker".to_vec()),
        ("SCHILY.xattr.security.capability", CAPABILITY.to_vec()),
        ("SCHILY.xattr.system.posix_acl_access", acl),
    ];
    file.write(&mut out);
    let mut suid = Entry::new("d/suid", b'0', 0o4755);
    suid.data = b"x";
    suid.write(&mut out);
    let mut hard = Entry::new("d/hard", b'1', 0o644);
    hard.link = "d/f";
    hard.write(&mut out);
    let mut sym = Entry::new("d/sym", b'2', 0o777);
    sym.link = "f";
    sym.write(&mut out);
    let mut late = Entry::new("d/", b'5', 0o700);
    late.mtime = 77;
    late.write(&mut out);
    out.extend_from_slice(&[0; 1024]);
    out
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// The SHA-256 of a file by the `sha256sum` of the host.
fn sha256_of(file: &Path) -> String {
    let out = Command::new("sha256sum").arg(file).output().expect("sha256sum");
    assert!(out.status.success(), "sha256sum {}", file.display());
    String::from_utf8(out.stdout).unwrap().split_whitespace().next().unwrap().to_string()
}

/// The tool NAME of the pin for this host, after its SHA-256 matches the pin.
fn pinned_tool(dir: &Path, tool: &str) -> PathBuf {
    let arch = std::env::consts::ARCH;
    let file = format!("{tool}.erofs-{arch}-Linux-full");
    let (_, _, sha, _) = PINS.iter().find(|p| p.1 == file).unwrap_or_else(|| panic!("no pin for {file}"));
    let path = dir.join(&file);
    assert_eq!(&sha256_of(&path), sha, "{file} is not the pinned file");
    path
}

/// Run `mkfs.erofs --tar=f IMAGE` with `tar` on stdin; the exit status and stderr.
fn mkfs(mkfs: &Path, tar: Vec<u8>, image: &Path) -> (bool, String) {
    let mut child = Command::new(mkfs)
        .arg("--tar=f")
        .arg(image)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mkfs.erofs");
    let mut stdin = child.stdin.take().unwrap();
    // The tool can stop before it reads all of the stream: ignore a broken pipe.
    let feeder = std::thread::spawn(move || {
        let _ = stdin.write_all(&tar);
    });
    let out = child.wait_with_output().expect("mkfs.erofs");
    feeder.join().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn dump(tool: &Path, image: &Path, path: &str) -> String {
    let out =
        Command::new(tool).arg(format!("--path={path}")).arg(image).env_clear().env("TZ", "UTC").output().unwrap();
    assert!(out.status.success(), "dump.erofs {path}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The run of the pinned `mkfs.erofs` on the fixture, and its refusals.
#[test]
fn mkfs_erofs_keeps_the_records_of_a_tar_stream_and_refuses_what_it_cannot() {
    let Some(dir) = std::env::var_os("POD_EROFS_DIR").map(PathBuf::from) else {
        eprintln!("POD_EROFS_DIR is not set: the run of mkfs.erofs is skipped");
        return;
    };
    let (mkfs_bin, dump_bin, fsck_bin) =
        (pinned_tool(&dir, "mkfs"), pinned_tool(&dir, "dump"), pinned_tool(&dir, "fsck"));
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("erofs");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();

    let image = work.join("fixture.erofs");
    let (ok, log) = mkfs(&mkfs_bin, fixture(), &image);
    assert!(ok, "mkfs.erofs failed: {log}");
    let bytes = std::fs::read(&image).unwrap();
    // The exact bytes of the three xattrs are in the image.
    assert!(contains(&bytes, b"m1-marker"));
    assert!(contains(&bytes, &CAPABILITY));
    assert!(contains(&bytes, &ACL));
    assert!(contains(&bytes, &ACL_TAIL));

    let file = dump(&dump_bin, &image, "/d/f");
    assert!(file.contains("Links: 2"), "hard link: {file}");
    assert!(file.contains("Uid: 1000   Gid: 2000"), "numeric ids: {file}");
    // The last record of a directory gives its mode and its time.
    let late = dump(&dump_bin, &image, "/d");
    assert!(late.contains("Access: 0700"), "late mode: {late}");
    assert!(late.contains("1970-01-01 00:01:17"), "late time: {late}");

    // The files read back: the data, the symbolic link and the hard link.
    let out = work.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let status =
        Command::new(&fsck_bin).arg(format!("--extract={}", out.display())).arg(&image).env_clear().status().unwrap();
    assert!(status.success(), "fsck.erofs --extract");
    assert_eq!(std::fs::read(out.join("d/f")).unwrap(), b"hello\n");
    assert_eq!(std::fs::read_link(out.join("d/sym")).unwrap(), Path::new("f"));
    use std::os::unix::fs::MetadataExt;
    // `dump.erofs` shows the low nine bits of the mode only: read the setuid bit from the files.
    assert_eq!(std::fs::metadata(out.join("d/suid")).unwrap().mode() & 0o7777, 0o4755);
    assert_eq!(std::fs::metadata(out.join("d/f")).unwrap().ino(), std::fs::metadata(out.join("d/hard")).unwrap().ino());

    // An id above 32 bits wraps with no error: the caller bounds the ids of the stream.
    let mut wide = Entry::new("f", b'0', 0o644);
    wide.pax = vec![("uid", b"4294967301".to_vec())];
    let mut tar = Vec::new();
    wide.write(&mut tar);
    tar.extend_from_slice(&[0; 1024]);
    let wrapped = work.join("wrapped.erofs");
    let (ok, log) = mkfs(&mkfs_bin, tar, &wrapped);
    assert!(ok, "mkfs.erofs refused a wide id: {log}");
    assert!(dump(&dump_bin, &wrapped, "/f").contains("Uid: 5 "), "wide id");

    // A hard link to a path that the stream does not hold gives a failure and no image.
    let mut dangling = Entry::new("h", b'1', 0o644);
    dangling.link = "missing";
    let mut tar = Vec::new();
    dangling.write(&mut tar);
    tar.extend_from_slice(&[0; 1024]);
    let missing = work.join("missing.erofs");
    let (ok, log) = mkfs(&mkfs_bin, tar, &missing);
    assert!(!ok, "mkfs.erofs took a hard link with no target");
    assert!(log.contains("<E>"), "no error line: {log}");

    // A stream that is not a tar gives a failure and no image.
    let broken = work.join("broken.erofs");
    let (ok, log) = mkfs(&mkfs_bin, vec![0x5a; 2048], &broken);
    assert!(!ok, "mkfs.erofs took a stream that is not a tar");
    assert!(log.contains("<E>"), "no error line: {log}");
    assert!(!broken.exists() || std::fs::metadata(&broken).unwrap().len() == 0, "an image of a failed run");
}
