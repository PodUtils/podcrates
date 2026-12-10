use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use pod_core::entropy::{Entropy, OsEntropy};

use super::*;

const NAME: &str = "mw-1.ssh.test";

fn dir() -> PathBuf {
    let mut random = [0u8; 8];
    OsEntropy.fill(&mut random).unwrap();
    let dir = std::env::temp_dir().join(format!("podrelay-certs-{:016x}", u64::from_le_bytes(random)));
    pod_core::files::private_dir(&dir).unwrap();
    dir
}

/// The modification time of each pair: a new one for each, so that the watch
/// sees each change also where the file system keeps coarse times.
static MODIFIED: AtomicU64 = AtomicU64::new(1_000_000);

/// A new pair of `names` in `dir`; the DER of its leaf.
fn write_pair(dir: &Path, names: &[&str]) -> Vec<u8> {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    let cert = rcgen::CertificateParams::new(names).unwrap().self_signed(&key).unwrap();
    std::fs::write(dir.join("chain.pem"), cert.pem()).unwrap();
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(MODIFIED.fetch_add(1, Ordering::Relaxed));
    std::fs::File::options().write(true).open(dir.join("chain.pem")).unwrap().set_modified(at).unwrap();
    let path = dir.join("key.pem");
    std::fs::write(&path, key.serialize_pem()).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    cert.der().to_vec()
}

fn served_der(served: &Served) -> Vec<u8> {
    served.current().and_then(|pair| pair.cert.first().map(|c| c.as_ref().to_vec())).unwrap_or_default()
}

/// The pair of `dir`, read and served as the start does.
fn kept(dir: &Path, cover: bool) -> Kept {
    let mut files = Files::new(dir.join("chain.pem"), dir.join("key.pem"));
    let (pair, _) = files.load().unwrap();
    Kept { source: Source::Files(files), served: Served::new(Some(pair)), names: vec![NAME.into()], cover }
}

/// A new pair in the files is served after the next watch with no SIGHUP,
/// as a host with no SIGHUP needs; the line names the new pair.
#[tokio::test]
async fn a_change_of_the_files_is_served_after_the_next_watch() {
    let dir = dir();
    let first = write_pair(&dir, &[NAME]);
    let kept = kept(&dir, false);
    let served = kept.served.clone();
    assert_eq!(served_der(&served), first);
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let said = lines.clone();
    let events: Arc<dyn Events> = Arc::new(move |event: Event| said.lock().unwrap().push(event.to_string()));
    let task = tokio::spawn(keep(kept, Hangups::take(), Duration::from_millis(20), events));
    let second = write_pair(&dir, &[NAME]);
    let started = std::time::Instant::now();
    while served_der(&served) != second {
        assert!(started.elapsed() < Duration::from_secs(10), "the new pair is not served: {:?}", lines.lock().unwrap());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    task.abort();
    let lines = lines.lock().unwrap();
    assert!(
        lines.iter().any(|l| l.contains("a file changed: read") && l.contains("for the next handshakes")),
        "{lines:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A pair that does not load, a wildcard leaf, and under `--cover` a leaf
/// with no `--name` each keep the pair of before, and the line says so.
#[test]
fn a_pair_that_does_not_load_or_that_the_cover_refuses_keeps_the_pair_of_before() {
    let dir = dir();
    let first = write_pair(&dir, &[NAME]);
    let mut kept = kept(&dir, true);
    std::fs::write(dir.join("chain.pem"), "not a certificate").unwrap();
    let said = kept.reload("SIGHUP").unwrap_err();
    assert!(said.starts_with("SIGHUP: ") && said.contains(&format!("{NAME}, until")), "{said}");
    assert!(said.ends_with("stays"), "{said}");
    assert_eq!(served_der(&kept.served), first);
    write_pair(&dir, &["*.ssh.test"]);
    let said = kept.reload("SIGHUP").unwrap_err();
    assert!(said.contains("wildcard") && said.ends_with("stays"), "{said}");
    write_pair(&dir, &["other.ssh.test"]);
    let said = kept.reload("SIGHUP").unwrap_err();
    assert!(said.contains("not the --name") && said.ends_with("stays"), "{said}");
    assert_eq!(served_der(&kept.served), first);
    let last = write_pair(&dir, &[NAME]);
    assert!(kept.reload("SIGHUP").is_ok());
    assert_eq!(served_der(&kept.served), last);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The watch says a failed read once, not at each look, and reads the files
/// again when they change after it.
#[test]
fn the_watch_says_a_failed_read_once() {
    let dir = dir();
    write_pair(&dir, &[NAME]);
    let mut kept = kept(&dir, false);
    assert!(kept.reload_if_changed().is_none(), "no change since the start");
    std::fs::write(dir.join("chain.pem"), "not a certificate").unwrap();
    assert!(matches!(kept.reload_if_changed(), Some(Err(_))));
    assert!(kept.reload_if_changed().is_none(), "the failure is said once");
    write_pair(&dir, &[NAME]);
    assert!(matches!(kept.reload_if_changed(), Some(Ok(_))));
    let _ = std::fs::remove_dir_all(&dir);
}
