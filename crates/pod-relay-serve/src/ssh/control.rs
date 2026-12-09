//! The owner's control socket of a covered relay (podssh #225, T-767): the
//! documents and the probes that `--cover` takes off the public listener are
//! served here instead, on a Unix socket of mode 0600 that the owner names
//! with `--control-socket PATH`. The socket is local: no TLS, no token, the
//! owner's file mode alone. A socket file that already exists is refused
//! rather than replaced, so the daemon never takes a socket that another
//! process made. The bind is `pod_core::files::bind_staged`: the socket
//! takes its mode in a private stage beside the path and is linked to the
//! path, and a path longer than a socket's address holds is bound through a
//! short way to the stage, so it lands at the path that was named.

#[cfg(unix)]
mod unix {
    use std::path::{Path, PathBuf};

    /// The bytes of a socket's address for its path, with its NUL: 104 on
    /// macOS and the BSDs, 108 on Linux.
    pub(crate) fn room() -> usize {
        // SAFETY: a sockaddr_un of zeros is a valid value; only its size is read.
        unsafe { std::mem::zeroed::<libc::sockaddr_un>() }.sun_path.len()
    }

    /// Whether `path` fits a socket's address of `room` bytes, with its NUL.
    pub(crate) fn fits(path: &Path, room: usize) -> bool {
        path.as_os_str().len() < room
    }

    /// The owner's control socket, bound and of mode 0600.
    pub struct Control {
        path: PathBuf,
        listener: Option<std::os::unix::net::UnixListener>,
        /// The bytes that a socket's address holds, when the path passed
        /// them and a short way to its stage bound it.
        linked: Option<usize>,
    }

    impl Control {
        /// Bind `path` of mode 0600: a file that exists already and a path
        /// that cannot be bound are each refused with why. A path that does
        /// not fit a socket's address is bound through a short way to its
        /// stage, or refused with why.
        pub fn bind(path: &str) -> Result<Control, String> {
            let at = Path::new(path);
            // A dangling link is a file that exists, too.
            if at.exists() || at.symlink_metadata().is_ok() {
                return Err(format!("{path} exists: remove it, or name another --control-socket"));
            }
            // Mode 0600 from the first instant: no window of the umask's mode.
            let listener = pod_core::files::bind_staged(at, 0o600).map_err(|e| {
                // pod-core's own lines of a name or a race name the path.
                let why = e.to_string();
                if why.starts_with(path) { why } else { format!("{path}: {why}") }
            })?;
            let room = room();
            let linked = (!fits(at, room)).then_some(room);
            Ok(Control { path: at.to_path_buf(), listener: Some(listener), linked })
        }

        /// The path of the socket, as the first line names it.
        pub fn path(&self) -> &Path {
            &self.path
        }

        /// The words of the first line for a path that passed a socket's
        /// address: a client too must reach it by a shorter path.
        pub fn note(&self) -> Option<String> {
            self.linked.map(|room| {
                format!(
                    "a path of {} bytes, more than a socket's address holds here ({}): a client reaches it by a \
                     shorter one, a link to its directory or a relative path",
                    self.path.as_os_str().len(),
                    room - 1
                )
            })
        }

        /// The listener of tokio, taken once: none for a second take or a
        /// socket that tokio cannot take.
        pub fn take(&mut self) -> Option<tokio::net::UnixListener> {
            let listener = self.listener.take()?;
            listener.set_nonblocking(true).ok()?;
            tokio::net::UnixListener::from_std(listener).ok()
        }
    }

    impl Drop for Control {
        /// The socket file goes with the daemon, so that the next start binds.
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(unix)]
pub use unix::Control;

/// Where there is no Unix socket the owner's control socket is refused at
/// the bind, so that the flag does not pass in silence.
#[cfg(not(unix))]
mod other {
    use std::path::Path;

    /// The owner's control socket: never bound on this OS.
    pub struct Control(());

    impl Control {
        /// Refuse `path`: this OS has no Unix socket for it.
        pub fn bind(path: &str) -> Result<Control, String> {
            Err(format!("{path}: the control socket needs a Unix OS: this OS has no Unix socket here"))
        }

        /// The path of the socket: none is ever bound.
        pub fn path(&self) -> &Path {
            Path::new("")
        }

        /// The words of the first line: none.
        pub fn note(&self) -> Option<String> {
            None
        }
    }
}

#[cfg(not(unix))]
pub use other::Control;

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use std::path::PathBuf;

    use super::Control;
    use super::unix::{fits, room};

    fn top(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        std::env::temp_dir().join(format!("pod-relay-serve-{tag}-{}-{nanos:08x}", std::process::id()))
    }

    /// One rule for each system: a path fits when its bytes and its NUL do.
    #[test]
    fn a_path_fits_when_its_bytes_and_its_nul_do() {
        for room in [104, 108] {
            for (len, fit) in [(1, true), (room - 1, true), (room, false), (120, false)] {
                let path = PathBuf::from(format!("/{}", "x".repeat(len - 1)));
                assert_eq!(path.as_os_str().len(), len);
                assert_eq!(fits(&path, room), fit, "{len} bytes in {room}");
            }
        }
        assert!(room() == 104 || room() == 108, "{}", room());
    }

    /// A directory of 120 bytes and more, which the system refuses to bind
    /// in directly, takes the socket at the path that was named, and a
    /// client reaches it through a short link of its own; nothing of the
    /// bind's stage stays beside it. A file name past the 255 bytes of a
    /// name is one line that names the path.
    #[test]
    fn a_socket_in_a_directory_past_the_address_is_bound_at_its_path() {
        let top = top("t857");
        let mut dir = top.clone();
        while dir.as_os_str().len() < 120 {
            dir.push("d".repeat(20));
        }
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("control.sock");
        assert!(!fits(&path, room()));
        assert!(std::os::unix::net::UnixListener::bind(&path).is_err(), "the system refuses the path itself");

        let control = Control::bind(path.to_str().unwrap()).unwrap();
        assert!(std::fs::symlink_metadata(&path).unwrap().file_type().is_socket());
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from("control.sock")], "the stage stayed beside the socket");
        // The client's own short link: in /tmp, as $TMPDIR can be long itself.
        let short = if std::path::Path::new("/tmp").is_dir() { PathBuf::from("/tmp") } else { std::env::temp_dir() };
        let link = short.join(format!("pod-relay-serve-link-{}", std::process::id()));
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        let client = std::os::unix::net::UnixStream::connect(link.join("control.sock"));
        let _ = std::fs::remove_file(&link);
        assert!(client.is_ok(), "{client:?}");
        drop(control);

        let name = dir.join("n".repeat(256));
        let refused = Control::bind(name.to_str().unwrap()).err().expect("a name of 256 bytes");
        assert!(refused.starts_with(name.to_str().unwrap()), "{refused}");
        assert!(refused.contains("give a file name of 1 to 255 bytes"), "{refused}");
        let _ = std::fs::remove_dir_all(&top);
    }

    /// The daemon's socket at a path that passes the address: bound at that
    /// path, of mode 0600, said on the first line, and gone with the daemon;
    /// a second bind of the path is refused.
    #[test]
    fn a_control_socket_past_the_address_is_bound_of_mode_0600_and_said() {
        let top = top("t857c");
        let mut dir = top.clone();
        while dir.as_os_str().len() < 120 {
            dir.push("c".repeat(20));
        }
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("control.sock");
        let control = Control::bind(path.to_str().unwrap()).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let note = control.note().expect("the first line says how a client reaches it");
        assert!(note.contains(&format!("a path of {} bytes", path.as_os_str().len())), "{note}");
        let again = Control::bind(path.to_str().unwrap()).err().expect("a second bind of the path");
        assert!(again.contains("exists"), "{again}");
        drop(control);
        assert!(!path.exists(), "the socket went with the daemon");

        // A path that fits takes no link, and says nothing of it.
        let short = top.join("s.sock");
        if fits(&short, room()) {
            let control = Control::bind(short.to_str().unwrap()).unwrap();
            assert_eq!(control.note(), None);
        }
        let _ = std::fs::remove_dir_all(&top);
    }
}
