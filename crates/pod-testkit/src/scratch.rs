//! Temporary paths reserved by one test. The caller removes the path.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn reserve<T>(prefix: &str, path: impl Fn(&str) -> PathBuf, create: impl Fn(&Path) -> io::Result<T>) -> (PathBuf, T) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    assert_eq!(Path::new(prefix).file_name(), Some(prefix.as_ref()), "expected a file name");
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = path(&format!("{prefix}-{}-{n}", std::process::id()));
        match create(&path) {
            Ok(value) => return (path, value),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || e.kind() == io::ErrorKind::AddrInUse => continue,
            Err(e) => panic!("could not reserve {}: {e}", path.display()),
        }
    }
}

/// Create a new directory. A directory left by an earlier run stays intact.
pub fn dir(prefix: &str) -> PathBuf {
    let parent = std::env::temp_dir();
    reserve(
        prefix,
        |name| parent.join(name),
        |path| {
            let builder = &mut std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(builder, 0o700);
            builder.create(path)
        },
    )
    .0
}

/// Bind at a new socket path that fits the address of a Unix socket.
#[cfg(unix)]
pub fn socket<T>(prefix: &str, bind: impl Fn(&Path) -> io::Result<T>) -> (PathBuf, T) {
    reserve(prefix, crate::host::socket_path, bind)
}
