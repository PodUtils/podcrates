//! What this machine's `binfmt_misc` registrations say, read rather than assumed.
//!
//! **This is the mechanism that docker and podman use.** `binfmt_misc` lets
//! the kernel hand an ELF that it cannot execute to a registered interpreter,
//! which for a foreign architecture is `qemu-user`. This module reads the
//! registrations out of `/proc/sys/fs/binfmt_misc`, or out of a directory
//! that the caller names, and matches a header by the rule of the kernel.
//! It never registers one: a registration in the initial user namespace is
//! a change of the whole machine. `pod-enter` (`binfmt::register`)
//! registers in a user namespace of the caller alone.
//!
//! **It is in this crate because two different callers need it, and a
//! second copy drifts.** The entry of a payload asks "can this machine
//! execute a foreign image, and how" ([`super::interp`] does not);
//! [`super::interp`] asks the mirror-image question, "is an interpreter
//! registered for MY OWN architecture, so is this measurement the emulator's".
//!
//! **`/proc/sys/fs/binfmt_misc` is a real host file and `qemu-user` does not
//! emulate it**, which is what makes the second question answerable at all.
//! Measured: under `qemu-aarch64-static`, `/proc/cpuinfo` reports
//! an ARMv8 processor and `readlink /proc/self/exe` names the guest binary, so
//! both are the emulator's answers; `/proc/sys/fs/binfmt_misc` is the host's.

use std::io::Read;
use std::path::Path;

/// Where the kernel exposes its registrations.
pub const BINFMT_DIR: &str = "/proc/sys/fs/binfmt_misc";

/// The most bytes of a registration file that the reader takes: a
/// registration line has at most 1920 bytes, so a larger file is not one.
const MOST: u64 = 8192;

/// One registration, as this module reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub name: String,
    pub interpreter: String,
    pub enabled: bool,
    /// The `F` flag: the interpreter is opened at registration time and held
    /// open, so it is reachable from inside a chroot that does not contain it.
    pub fix_binary: bool,
    /// The ELF `e_machine` the magic selects on, in the byte order that the
    /// magic gives, where the module could read one.
    pub machine: Option<u16>,
    /// The byte of the file where the magic starts. `usize::MAX` where the
    /// file gives no number: the registration then selects no file.
    pub offset: usize,
    /// The magic, as bytes. Empty for a registration by extension.
    pub magic: Vec<u8>,
    /// The mask, one byte for each byte of the magic: `0xff` where the
    /// registration gives no mask.
    pub mask: Vec<u8>,
}

impl Registration {
    /// Does the registration select a file that starts with `head`? The rule
    /// of the kernel: `head[offset + i] & mask[i] == magic[i] & mask[i]` for
    /// each byte of the magic. A byte past `head` matches only where the
    /// mask frees it. A registration by extension selects no header.
    pub fn selects(&self, head: &[u8]) -> bool {
        if self.magic.is_empty() || self.offset == usize::MAX {
            return false;
        }
        self.magic.iter().zip(&self.mask).enumerate().all(|(i, (m, k))| {
            match self.offset.checked_add(i).and_then(|at| head.get(at)) {
                Some(h) => h & k == m & k,
                None => *k == 0,
            }
        })
    }
}

/// The first 20 bytes of an ELF header: the class (`ELFCLASS64` or
/// `ELFCLASS32`), the byte order, `EV_CURRENT`, the OS ABI 0, `ET_EXEC` and
/// the machine in the byte order of the header. This is the magic of a
/// registration of qemu-user, and the header that a reader matches against
/// a registration with [`Registration::selects`].
pub const fn elf_header(machine: u16, class64: bool, big_endian: bool) -> [u8; 20] {
    let mut h = [0u8; 20];
    h[0] = 0x7f;
    h[1] = b'E';
    h[2] = b'L';
    h[3] = b'F';
    h[4] = if class64 { 2 } else { 1 };
    h[5] = if big_endian { 2 } else { 1 };
    h[6] = 1;
    let (kind, m) = if big_endian {
        (2u16.to_be_bytes(), machine.to_be_bytes())
    } else {
        (2u16.to_le_bytes(), machine.to_le_bytes())
    };
    h[16] = kind[0];
    h[17] = kind[1];
    h[18] = m[0];
    h[19] = m[1];
    h
}

/// The bytes of a run of hex digits with no separator, or `None`.
fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || s.len() > 256 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// The `e_machine` that a magic selects on: bytes 18 and 19 of the file,
/// in the byte order of byte 5 where the magic holds it (else little
/// endian). A magic that does not reach byte 19 does not select on the
/// architecture.
fn machine_of(offset: usize, magic: &[u8]) -> Option<u16> {
    let at = |byte: usize| byte.checked_sub(offset).and_then(|i| magic.get(i)).copied();
    let m = [at(18)?, at(19)?];
    Some(if at(5) == Some(2) { u16::from_be_bytes(m) } else { u16::from_le_bytes(m) })
}

/// A registration from the text of its file in `binfmt_misc`.
fn parse(name: String, text: &str) -> Registration {
    let mut r = Registration {
        name,
        interpreter: String::new(),
        enabled: false,
        fix_binary: false,
        machine: None,
        offset: 0,
        magic: Vec::new(),
        mask: Vec::new(),
    };
    let mut mask = None;
    for line in text.lines().map(str::trim) {
        if line == "enabled" {
            r.enabled = true;
        } else if let Some(v) = line.strip_prefix("interpreter ") {
            r.interpreter = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("flags:") {
            r.fix_binary = v.contains('F');
        } else if let Some(v) = line.strip_prefix("offset ") {
            r.offset = v.trim().parse().unwrap_or(usize::MAX);
        } else if let Some(v) = line.strip_prefix("magic ") {
            // A magic that does not read selects nothing.
            r.magic = unhex(v.trim()).unwrap_or_default();
        } else if let Some(v) = line.strip_prefix("mask ") {
            mask = unhex(v.trim());
        }
    }
    let mask = mask.unwrap_or_default();
    r.mask = (0..r.magic.len()).map(|i| mask.get(i).copied().unwrap_or(0xff)).collect();
    if r.offset != usize::MAX {
        r.machine = machine_of(r.offset, &r.magic);
    }
    r
}

/// The enabled registrations in `dir`, in the order of their names. A
/// directory that does not open gives none. The control files `register`
/// and `status` are not registrations.
pub fn registrations_in(dir: &Path) -> Vec<Registration> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<_> = rd.flatten().map(|e| e.file_name()).collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        if name == "register" || name == "status" {
            continue;
        }
        let mut text = String::new();
        let read = std::fs::File::open(dir.join(&name)).and_then(|f| f.take(MOST).read_to_string(&mut text));
        if read.is_err() {
            continue;
        }
        let r = parse(name.to_string_lossy().into_owned(), &text);
        if r.enabled {
            out.push(r);
        }
    }
    out
}

/// Every enabled registration this machine carries.
pub fn registrations() -> Vec<Registration> {
    registrations_in(Path::new(BINFMT_DIR))
}

/// The first enabled registration in `dir` that selects a file that starts
/// with `head` (the rule of the kernel, [`Registration::selects`]), and the
/// count of the enabled ones. A directory that does not open gives none.
///
/// A caller names the directory: a process whose `/proc` has no
/// `binfmt_misc` mount reads the registrations of the host through a
/// descriptor. The match on the whole header tells apart two architectures
/// with one machine number: ppc64 and ppc64le are both 21.
pub fn find_for_header(dir: &Path, head: &[u8]) -> (Option<Registration>, usize) {
    let all = registrations_in(dir);
    let count = all.len();
    (all.into_iter().find(|r| r.selects(head)), count)
}

/// The ELF `e_machine` of the binary you are reading this in.
///
/// **The OWN machine number of this binary**, which is a different question
/// from the image's and is the one [`super::interp`] asks. It comes from
/// `target_arch` here, in one place. A caller that maps the OCI name of the
/// host platform to a machine number (the table of `pod-enter`,
/// `binfmt::arch`) must check that the two agree: a value in two places
/// with no check is the value that drifts.
pub const SELF_MACHINE: u16 = self_machine();

const fn self_machine() -> u16 {
    #[cfg(target_arch = "x86_64")]
    {
        0x3e
    }
    #[cfg(target_arch = "aarch64")]
    {
        0xb7
    }
    #[cfg(target_arch = "x86")]
    {
        0x03
    }
    #[cfg(target_arch = "arm")]
    {
        0x28
    }
    #[cfg(target_arch = "riscv64")]
    {
        0xf3
    }
    #[cfg(target_arch = "loongarch64")]
    {
        0x102
    }
    #[cfg(target_arch = "powerpc64")]
    {
        0x15
    }
    #[cfg(target_arch = "s390x")]
    {
        0x16
    }
    // No fallback. On an architecture with no machine number here, the
    // emulator check would silently answer "native".
    #[cfg(not(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "x86",
        target_arch = "arm",
        target_arch = "riscv64",
        target_arch = "loongarch64",
        target_arch = "powerpc64",
        target_arch = "s390x",
    )))]
    {
        compile_error!("pod-hostprobe has no ELF machine number for this target_arch; add it to src/binfmt.rs")
    }
}

/// The first 20 bytes of the ELF header of this binary: [`SELF_MACHINE`],
/// with the class and the byte order of the target. A registration that
/// selects it routes a binary of this architecture to an interpreter.
pub const SELF_HEADER: [u8; 20] =
    elf_header(SELF_MACHINE, cfg!(target_pointer_width = "64"), cfg!(target_endian = "big"));

#[cfg(test)]
mod tests;
