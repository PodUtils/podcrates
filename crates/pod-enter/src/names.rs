//! The names that the caller gives: the variables that the payload and the
//! interposer read, the files on disk, and the word at the start of a line
//! on the error writer. The crate reads none of these variables. It only
//! writes them into the environment of a payload, removes them from it,
//! or names them in a refusal.

/// The names of a caller. Each field is `&'static str`, so a caller can
/// keep its names in a `const`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names {
    /// The name of the product at the start of a line on the error writer
    /// (`NAME: ...`).
    pub product: &'static str,
    /// The variable of a request for a launch rung. The caller reads it
    /// before it builds the plan. The entry removes it from the
    /// environment of each payload, so a nested run starts with no
    /// request.
    pub mode_request: &'static str,
    /// The variable that names the rung that the entry entered. The entry
    /// sets it beside each exec and removes each older value.
    pub mode_active: &'static str,
    /// The variable that allows the persistent cache rung. A refusal of
    /// the ladder names it.
    pub cache: &'static str,
    /// The variable of the table of path maps of the entry with no chroot,
    /// which the interposer reads.
    pub maps: &'static str,
    /// The variable that carries the library directories of the image to
    /// the interposer. `host_env` sets it to the list that it gives to
    /// `LD_LIBRARY_PATH`: a payload can change `LD_LIBRARY_PATH`, and the
    /// interposer reads this variable for the loader of each dynamic
    /// child.
    pub lib_path: &'static str,
    /// The variable of the exec table of a confined payload on the entry
    /// with no chroot (`pod_confine::ExecTable::encode`). The entry sets
    /// it where the plan has a confinement and removes each other value;
    /// the interposer checks each program that it routes through the
    /// loader against it (`pod_confine::exec::allows_in`).
    pub exec_table: &'static str,
    /// The variable of the write table of a confined payload on the entry
    /// with no chroot (`pod_confine::Spec::table` of `Access::WRITE`, in
    /// the text of `PathTable::encode`). Landlock governs no change of
    /// mode, owner or times, so the interposer refuses `chmod`, `chown` and
    /// `utimensat` of a file that the table does not cover. The entry sets
    /// it where the plan has a confinement and removes each other value.
    pub write_table: &'static str,
    /// The variable of the device list of a container record.
    pub device_spec: &'static str,
    /// The variable of the device table that the interposer serves.
    pub device_fds: &'static str,
    /// The marker file of a complete cache directory.
    pub cache_marker: &'static str,
    /// The name of the memfd of a payload (`/memfd:NAME` in
    /// `/proc/PID/exe`).
    pub memfd_label: &'static str,
    /// The guest paths that the interposer of the caller never rewrites
    /// (`/proc` and its own directory). `Maps::new` refuses a volume whose
    /// guest side is one of them or is under one: the pair would never
    /// match. The default is none.
    pub reserved: &'static [&'static str],
}

impl Names {
    /// The names of this crate, for a caller that has no names of its own.
    pub const DEFAULT: Names = Names {
        product: "pod-enter",
        mode_request: "POD_ENTER_MODE",
        mode_active: "POD_ENTER_ACTIVE_MODE",
        cache: "POD_ENTER_CACHE",
        maps: "POD_ENTER_MAPS",
        lib_path: "POD_ENTER_LIB_PATH",
        exec_table: "POD_ENTER_EXEC_TABLE",
        write_table: "POD_ENTER_WRITE_TABLE",
        device_spec: "POD_ENTER_DEVICE_SPEC",
        device_fds: "POD_ENTER_DEVICE_FDS",
        cache_marker: ".pod-enter-cache-complete",
        memfd_label: "pod-enter-payload",
        reserved: &[],
    };
}

impl Default for Names {
    fn default() -> Names {
        Names::DEFAULT
    }
}

/// The name of an environment entry `NAME=VALUE`: the bytes before the
/// first `=`, or the whole entry where it has none. The value can be any
/// bytes: `execve` takes bytes.
pub(crate) fn var_name(entry: &std::ffi::OsStr) -> &[u8] {
    use std::os::unix::ffi::OsStrExt;
    let b = entry.as_bytes();
    b.split(|c| *c == b'=').next().unwrap_or_default()
}

/// The value of the entry `NAME=VALUE` whose name is `name`, or `None`.
pub(crate) fn var_value<'a>(entry: &'a std::ffi::OsStr, name: &str) -> Option<&'a [u8]> {
    use std::os::unix::ffi::OsStrExt;
    entry.as_bytes().strip_prefix(name.as_bytes())?.strip_prefix(b"=")
}
