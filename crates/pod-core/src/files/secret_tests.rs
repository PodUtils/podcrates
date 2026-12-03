use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::super::{Others, new_temp_dir, read_own, read_own_bytes, read_private, read_private_up_to};
use super::read_secret;

/// A new private directory for one test, and a file `name` of mode 0600 in it.
fn scratch(label: &str, name: &str, body: &[u8]) -> (PathBuf, PathBuf) {
    let dir = new_temp_dir(&std::env::temp_dir(), &format!("pod-core-secret-{label}")).unwrap();
    let file = dir.join(name);
    std::fs::write(&file, body).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    (dir, file)
}

/// The result of `read`, which must come in 5 seconds. A read that waits
/// fails the test: an open of the FIFO for writing then frees it.
fn within<T: Send + 'static>(fifo: &Path, read: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(read());
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(value) => value,
        Err(_) => {
            let _ = std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(fifo);
            panic!("the read of a FIFO with no writer waited");
        }
    }
}

/// PodUtils/podssh#381: a FIFO with no writer at the path of a private file
/// is refused at once by each reader, not waited on.
#[test]
fn a_fifo_is_refused_at_once_by_each_reader() {
    let dir = new_temp_dir(&std::env::temp_dir(), "pod-core-secret-fifo").unwrap();
    let fifo = dir.join("key");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: mkfifo with a path that ends in NUL.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0, "mkfifo");
    type Reader = fn(&Path) -> Result<(), String>;
    let readers: [(&str, Reader); 5] = [
        ("read_secret", |p| read_secret(p, 1024).map(drop)),
        ("read_own", |p| read_own(p, Others::NoAccess).map(drop)),
        ("read_own_bytes", |p| read_own_bytes(p, Others::Read, 1024).map(drop)),
        ("read_private", |p| read_private(p).map(drop)),
        ("read_private_up_to", |p| read_private_up_to(p, 1 << 20).map(drop)),
    ];
    for (label, reader) in readers {
        let at = fifo.clone();
        let e = within(&fifo, move || reader(&at)).unwrap_err();
        assert!(e.contains("is not a regular file"), "{label}: {e}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_secret_of_its_owner_alone_is_read_whole() {
    let (dir, file) = scratch("whole", "key", b"\x00secret\xff");
    assert_eq!(read_secret(&file, 8).unwrap(), b"\x00secret\xff");
    let e = read_secret(&file, 7).unwrap_err();
    assert!(e.contains("holds more than 7 bytes") && !e.contains("secret\u{fffd}"), "{e}");
    let e = read_secret(&dir.join("none"), 8).unwrap_err();
    assert!(e.ends_with("no such file"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_secret_open_to_others_is_refused_with_its_mode() {
    let (dir, file) = scratch("mode", "key", b"hidden-words");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    let e = read_secret(&file, 1024).unwrap_err();
    assert!(e.contains("open to other users (mode 640)") && e.contains("chmod 600"), "{e}");
    assert!(!e.contains("hidden-words"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_secret_with_a_second_name_is_refused() {
    let (dir, file) = scratch("link", "key", b"hidden-words");
    std::fs::hard_link(&file, dir.join("other")).unwrap();
    let e = read_secret(&file, 1024).unwrap_err();
    assert!(e.contains("has 2 names (hard links)") && !e.contains("hidden-words"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_symbolic_link_to_a_secret_is_refused() {
    let (dir, file) = scratch("symlink", "key", b"hidden-words");
    let link = dir.join("via");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let e = read_secret(&link, 1024).unwrap_err();
    assert!(e.contains("is a symbolic link") && !e.contains("hidden-words"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_secret_of_another_user_is_refused() {
    if super::super::euid() != 0 {
        return; // Only root can give a file to another user.
    }
    let (dir, file) = scratch("owner", "key", b"hidden-words");
    let name = std::ffi::CString::new(file.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: chown with a path that ends in NUL.
    assert_eq!(unsafe { libc::chown(name.as_ptr(), 65534, 65534) }, 0, "chown");
    let e = read_secret(&file, 1024).unwrap_err();
    assert!(e.contains("belongs to another user") && !e.contains("hidden-words"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}
