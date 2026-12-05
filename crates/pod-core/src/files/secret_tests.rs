use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use pod_testkit::fifo;

use super::super::{
    Others, new_temp_dir, read_own, read_own_bytes, read_private, read_private_up_to, read_public, read_public_text,
};
use super::read_secret;

/// A new private directory for one test, and a file `name` of mode 0600 in it.
fn scratch(label: &str, name: &str, body: &[u8]) -> (PathBuf, PathBuf) {
    let dir = new_temp_dir(&std::env::temp_dir(), &format!("pod-core-secret-{label}")).unwrap();
    let file = dir.join(name);
    std::fs::write(&file, body).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    (dir, file)
}

/// PodUtils/podssh#381: a FIFO with no writer at the path of a private file
/// is refused at once by each reader, not waited on.
#[test]
fn a_fifo_is_refused_at_once_by_each_reader() {
    let dir = new_temp_dir(&std::env::temp_dir(), "pod-core-secret-fifo").unwrap();
    let fifo = dir.join("key");
    fifo::make(&fifo);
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
        let e = fifo::within(&fifo, move || reader(&at)).unwrap_err();
        assert!(e.contains("is not a regular file"), "{label}: {e}");
    }
    for label in ["read_public", "read_public_text"] {
        let at = fifo.clone();
        let text = label == "read_public_text";
        let e = fifo::within(&fifo, move || {
            if text { read_public_text(&at, 1024).map(drop) } else { read_public(&at, 1024).map(drop) }
        })
        .unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{label}: {e}");
        assert!(e.to_string().starts_with("not a regular file"), "{label}: {e}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A public file is read through a link and whatever its mode; one over the
/// bound, one that is not text, and one that is not there each give their
/// own kind of error.
#[test]
fn a_public_file_is_read_with_its_bound() {
    let (dir, file) = scratch("public", "grant", b"line\n");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let link = dir.join("via");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert_eq!(read_public_text(&link, 5).unwrap(), "line\n");
    assert_eq!(read_public(&file, 4).unwrap_err().kind(), std::io::ErrorKind::FileTooLarge);
    std::fs::write(&file, b"\xff").unwrap();
    assert_eq!(read_public_text(&file, 5).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(read_public(&dir.join("none"), 5).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    assert_eq!(read_public(&dir, 5).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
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
