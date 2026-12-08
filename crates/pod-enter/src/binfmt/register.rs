//! The registration of qemu-user in a user namespace of the caller.
//!
//! From Linux 6.7 a user namespace can mount a `binfmt_misc` instance of
//! its own. The kernel gives an exec to the instance of the user namespace
//! of the process, or of the nearest parent namespace that has one. So a
//! process that made a user and a mount namespace mounts its instance on
//! `/proc/sys/fs/binfmt_misc` of its own mount namespace and registers a
//! static qemu-user of the host there with the flag `F`: the kernel opens
//! the interpreter at the registration, in the root of the process, and
//! holds it. The payload runs in that user namespace (or in one nested
//! under it), so each exec of a foreign ELF file in the image goes to qemu,
//! with no file of the host in the image and no change of the host.
//!
//! Only in a user namespace that the caller made. In the initial one the
//! mount gives the instance of the host, and a registration there changes
//! the whole machine. [`register`] refuses it.
//!
//! The mount is always a new one, also where the directory shows
//! registrations already: a mount namespace that a process copied shows
//! the instance of the host there, and a root caller whose user namespace
//! maps uid 0 to 0 can write to it. A mount in this user namespace gives
//! the instance of this user namespace (the kernel keys the instance by
//! it), so the write goes to that instance alone. Where that instance is
//! the top mount already, the kernel refuses the mount with `EBUSY`, and
//! the registration takes it.
//!
//! `Prepared` holds each path and the line before a fork, and
//! `Prepared::apply` does system calls alone: a forked child can call it.

use std::path::Path;

use pod_hostprobe::sys::{self, CBuf, Errno};

use super::BINFMT_DIR;
use super::arch::{Arch, Emulator};

/// The flags of a registration: `P` keeps `argv[0]` (qemu reads
/// `AT_FLAGS`), `O` gives qemu the file as a descriptor, `F` opens the
/// interpreter now.
pub const FLAGS: &str = "POF";

/// The bytes of a registration file that the read back takes: the line
/// has at most 1920 bytes, so the file is shorter.
const READ_BACK: usize = 4096;

/// The step of a registration that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The mount of the instance of the user namespace.
    Mount,
    /// The open of the file `register` of the instance.
    Open,
    /// The write of the line into `register`.
    Write,
    /// The read of the registration file after the write.
    ReadBack,
    /// The registration file is not enabled with the flag `F` and the
    /// interpreter of the line (errno 0).
    NotTaken,
}

/// A registration of one interpreter, prepared before a fork.
pub struct Prepared {
    name: String,
    interpreter: String,
    line: Vec<u8>,
    fstype: CBuf,
    dir: CBuf,
    register: CBuf,
    entry: CBuf,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared").field("name", &self.name).field("interpreter", &self.interpreter).finish()
    }
}

impl Prepared {
    /// The registration of `interpreter` for `arch` with the name
    /// `PREFIX` and the qemu name (for example `podvm-qemu-riscv64`). Err
    /// where the name or the interpreter cannot go in a line.
    pub fn new(arch: &Arch, interpreter: &Path, prefix: &str) -> Result<Prepared, String> {
        let name = format!("{prefix}{}", arch.qemu);
        let interp = interpreter
            .to_str()
            .ok_or_else(|| format!("the interpreter path {} is not UTF-8", interpreter.display()))?;
        let line = arch.register_line(&name, interp, FLAGS)?;
        let c = |s: String| CBuf::new(&s).ok_or_else(|| format!("{s:?} contains a NUL byte"));
        Ok(Prepared {
            fstype: c("binfmt_misc".to_string())?,
            dir: c(BINFMT_DIR.to_string())?,
            register: c(format!("{BINFMT_DIR}/register"))?,
            entry: c(format!("{BINFMT_DIR}/{name}"))?,
            name,
            interpreter: interp.to_string(),
            line: line.into_bytes(),
        })
    }

    /// The registration of `emulator` for `arch`: as [`Prepared::new`], where
    /// the emulator registers, and its `argv0_name` is the file name of
    /// `interpreter`. Err where the emulator runs the root itself or the file
    /// name differs.
    pub fn for_emulator(
        arch: &Arch,
        emulator: &Emulator,
        interpreter: &Path,
        prefix: &str,
    ) -> Result<Prepared, String> {
        if !emulator.registers() {
            return Err(format!("the emulator {} runs the root itself: it has no registration", emulator.name));
        }
        if let Some(want) = emulator.argv0_name()
            && interpreter.file_name().and_then(|n| n.to_str()) != Some(want)
        {
            return Err(format!(
                "the emulator {} reads its argv[0]: the file of the interpreter {} must be named {want}",
                emulator.name,
                interpreter.display()
            ));
        }
        Prepared::new(arch, interpreter, prefix)
    }

    /// The name of the registration.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The line that goes into `register`.
    pub fn line(&self) -> &[u8] {
        &self.line
    }

    /// Mount the instance of this user namespace, register where the name
    /// is not there, and read the registration back. The caller must be in
    /// a user and a mount namespace that it made ([`own_namespace`]). No
    /// allocation: async-signal-safe.
    pub fn apply(&self) -> Result<(), (Step, Errno)> {
        let flags = sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
        match sys::mount(&self.fstype, &self.dir, &self.fstype, flags) {
            // The kernel refuses a superblock on top of itself: the top mount
            // is the instance of this user namespace already.
            Ok(_) | Err(sys::EBUSY) => {}
            Err(e) => return Err((Step::Mount, e)),
        }
        let rdonly = sys::O_RDONLY | sys::O_CLOEXEC;
        let fd = match sys::open(&self.entry, rdonly, 0) {
            Ok(fd) => fd,
            Err(sys::ENOENT) => {
                let w = sys::open(&self.register, sys::O_WRONLY | sys::O_CLOEXEC, 0).map_err(|e| (Step::Open, e))?;
                // One write: the kernel parses each write as one registration.
                let n = sys::write(w, &self.line);
                let _ = sys::close(w);
                match n {
                    Ok(n) if n as usize == self.line.len() => {}
                    Ok(_) => return Err((Step::Write, sys::EIO)),
                    Err(e) => return Err((Step::Write, e)),
                }
                sys::open(&self.entry, rdonly, 0).map_err(|e| (Step::ReadBack, e))?
            }
            Err(e) => return Err((Step::ReadBack, e)),
        };
        let mut buf = [0u8; READ_BACK];
        let mut len = 0;
        let read = loop {
            match sys::read(fd, &mut buf[len..]) {
                Ok(0) => break Ok(()),
                Ok(n) => len += n as usize,
                Err(sys::EINTR) => {}
                Err(e) => break Err(e),
            }
            if len == buf.len() {
                break Ok(());
            }
        };
        let _ = sys::close(fd);
        read.map_err(|e| (Step::ReadBack, e))?;
        if taken(&buf[..len], self.interpreter.as_bytes()) { Ok(()) } else { Err((Step::NotTaken, Errno(0))) }
    }

    /// The words of a failed step.
    pub fn refusal(&self, (step, e): (Step, Errno)) -> String {
        let (dir, name) = (BINFMT_DIR, &self.name);
        match step {
            Step::Mount => format!(
                "mount -t binfmt_misc on {dir} in the user namespace: {} (a user namespace mounts an instance \
                 of its own from Linux 6.7)",
                e.name()
            ),
            Step::Open => format!("{dir}/register: {}", e.name()),
            Step::Write => format!("the registration of {} in {dir}/register: {}", self.interpreter, e.name()),
            Step::ReadBack => format!("{dir}/{name} after the registration: {}", e.name()),
            Step::NotTaken => format!(
                "{dir}/{name} is not enabled with the flag F and the interpreter {} after the registration",
                self.interpreter
            ),
        }
    }
}

/// Does the text of a registration file show it enabled, with the flag
/// `F`, for `interpreter`?
fn taken(text: &[u8], interpreter: &[u8]) -> bool {
    let lines = || text.split(|b| *b == b'\n').map(<[u8]>::trim_ascii);
    lines().any(|l| l == b"enabled")
        && lines().any(|l| l.strip_prefix(b"flags:").is_some_and(|f| f.contains(&b'F')))
        && lines().any(|l| l.strip_prefix(b"interpreter ").map(<[u8]>::trim_ascii) == Some(interpreter))
}

/// Err where `made` is false (the caller made no user namespace) or this
/// process is in the initial user namespace.
pub fn own_namespace(made: bool) -> Result<(), String> {
    if !made {
        return Err("the caller made no user namespace of its own".into());
    }
    let map = std::fs::read_to_string("/proc/self/uid_map").map_err(|e| format!("/proc/self/uid_map: {e}"))?;
    if pod_hostprobe::userns::is_initial_map(&map) {
        return Err("this process is in the initial user namespace: a registration there changes the host".into());
    }
    Ok(())
}

/// Register `interpreter` for `arch` in the instance of the user namespace
/// of this process, as `PREFIX` and the qemu name. `made` is true where the
/// caller made the user and the mount namespace of this process. Ok gives
/// the name of the registration. A second call for the same name reads the
/// registration back and writes no line.
pub fn register(arch: &Arch, interpreter: &Path, prefix: &str, made: bool) -> Result<String, String> {
    own_namespace(made)?;
    let p = Prepared::new(arch, interpreter, prefix)?;
    p.apply().map_err(|f| p.refusal(f))?;
    Ok(p.name)
}

#[cfg(test)]
mod tests;
