//! The architectures of a foreign image: one table for the OCI name, the
//! name of qemu-user, the ELF machine, the class, the byte order, and the
//! `binfmt_misc` magic and mask.
//!
//! The magic and the mask are the values of `scripts/qemu-binfmt-conf.sh`
//! of qemu 8.2.2, byte for byte. The magic is the ELF header of the row
//! (`pod_hostprobe::binfmt::elf_header`), so it cannot drift from the
//! machine, the class and the byte order. A registration selects a file
//! where `file[i] & mask[i] == magic[i] & mask[i]` for each byte.

use pod_hostprobe::binfmt::elf_header;

/// One architecture of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arch {
    /// The OCI name (`GOARCH`).
    pub oci: &'static str,
    /// Other names of the same architecture (`uname -m`, Debian).
    pub aliases: &'static [&'static str],
    /// The name of qemu-user: `qemu-NAME-static`.
    pub qemu: &'static str,
    /// The emulators of the row: qemu-user first, then the others.
    pub emulators: &'static [Emulator],
    /// The ELF `e_machine`.
    pub machine: u16,
    /// `ELFCLASS64` (else `ELFCLASS32`).
    pub class64: bool,
    /// `ELFDATA2MSB` (else `ELFDATA2LSB`).
    pub big_endian: bool,
    /// The magic of the registration: the first 20 bytes of an ELF header.
    pub magic: [u8; 20],
    /// The mask of the registration.
    pub mask: [u8; 20],
}

/// How an emulator runs a foreign program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmuKind {
    /// A `binfmt_misc` interpreter. `argv0_name` is the file name that the
    /// interpreter must have, where it reads its own `argv[0]`.
    Binfmt { argv0_name: Option<&'static str> },
    /// The emulator runs the root itself (`ROOT PROGRAM ARGS`): a run never
    /// registers it.
    OwnRoot,
}

/// An emulator that serves the programs of one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emulator {
    /// The name of the emulator.
    pub name: &'static str,
    /// The file name of its program.
    pub program: &'static str,
    /// The hosts (`uname -m`) that it runs on. No host: each host.
    pub hosts: &'static [&'static str],
    /// How it runs a program.
    pub kind: EmuKind,
}

impl Emulator {
    /// Does the emulator run on `host` (`uname -m`)?
    pub fn runs_on(&self, host: &str) -> bool {
        self.hosts.is_empty() || self.hosts.contains(&host)
    }

    /// Does a `binfmt_misc` registration take the emulator?
    pub fn registers(&self) -> bool {
        matches!(self.kind, EmuKind::Binfmt { .. })
    }

    /// The file name that the interpreter must have, if the kind fixes it.
    pub fn argv0_name(&self) -> Option<&'static str> {
        match self.kind {
            EmuKind::Binfmt { argv0_name } => argv0_name,
            EmuKind::OwnRoot => None,
        }
    }
}

/// r64m: amd64 programs on an aarch64 host. It reads its `argv[0]` to enter
/// its binfmt mode.
const R64M: Emulator = Emulator {
    name: "r64m",
    program: "r64m",
    hosts: &["aarch64"],
    kind: EmuKind::Binfmt { argv0_name: Some("r64m-binfmt") },
};

/// arm64emu-user: arm64, arm and i686 programs on an x86_64 host.
const ARM64EMU: Emulator =
    Emulator { name: "arm64emu-user", program: "arm64chroot", hosts: &["x86_64"], kind: EmuKind::OwnRoot };

/// The most bytes of a registration line (`MAX_REGISTER_LENGTH` of the
/// kernel).
pub const MAX_LINE: usize = 1920;

/// The mask of most rows: the OS ABI byte is free, and `e_type` takes
/// `ET_EXEC` (2) and `ET_DYN` (3).
const MASK_LE: [u8; 20] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff,
    0xff,
];
const MASK_BE: [u8; 20] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff,
    0xff,
];
/// x86: the class and the byte order bytes take one bit less (qemu's own).
const MASK_X86: [u8; 20] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xfe, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff,
    0xff,
];
/// loongarch64 (qemu's own): the OS ABI takes 0 to 3, and the ABI version
/// is free.
const MASK_LOONG: [u8; 20] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfc, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff,
    0xff,
];
/// ppc64le (qemu's own): the high byte of the machine is free.
const MASK_PPC64LE: [u8; 20] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff,
    0x00,
];

/// One row: qemu-user first, then `$extra` emulators.
macro_rules! row {
    ($oci:expr, $aliases:expr, $qemu:literal, ($machine:expr, $class64:expr, $big:expr), $mask:expr $(, $extra:expr)*) => {
        Arch {
            oci: $oci,
            aliases: $aliases,
            qemu: $qemu,
            emulators: &[
                Emulator {
                    name: "qemu-user",
                    program: concat!("qemu-", $qemu),
                    hosts: &[],
                    kind: EmuKind::Binfmt { argv0_name: None },
                }
                $(, $extra)*
            ],
            machine: $machine,
            class64: $class64,
            big_endian: $big,
            magic: elf_header($machine, $class64, $big),
            mask: $mask,
        }
    };
}

/// Each architecture that the entry can give to qemu-user.
pub const ARCHES: [Arch; 9] = [
    row!("amd64", &["x86_64"], "x86_64", (62, true, false), MASK_X86, R64M),
    row!("386", &["i386", "i686"], "i386", (3, false, false), MASK_X86, ARM64EMU),
    row!("arm64", &["aarch64"], "aarch64", (183, true, false), MASK_LE, ARM64EMU),
    row!("arm", &["armv7l", "armhf"], "arm", (40, false, false), MASK_LE, ARM64EMU),
    row!("riscv64", &[], "riscv64", (243, true, false), MASK_LE),
    row!("loong64", &["loongarch64"], "loongarch64", (258, true, false), MASK_LOONG),
    row!("ppc64le", &["ppc64el"], "ppc64le", (21, true, false), MASK_PPC64LE),
    row!("ppc64", &[], "ppc64", (21, true, true), MASK_BE),
    row!("s390x", &[], "s390x", (22, true, true), MASK_BE),
];

/// The row of an OCI name or of an alias.
pub fn by_name(arch: &str) -> Option<&'static Arch> {
    ARCHES.iter().find(|a| a.oci == arch || a.aliases.contains(&arch))
}

/// The ELF machine number of an OCI name or of an alias, from [`ARCHES`].
/// ppc64 and ppc64le have the same number: [`Arch::selects`] tells them
/// apart.
pub fn machine_for(arch: &str) -> Option<u16> {
    by_name(arch).map(|a| a.machine)
}

impl Arch {
    /// Does the header `head` (the first bytes of a file) select this row?
    pub fn selects(&self, head: &[u8]) -> bool {
        head.len() >= self.magic.len() && self.magic.iter().zip(&self.mask).zip(head).all(|((m, k), h)| h & k == m & k)
    }

    /// The line for `register` of `binfmt_misc`: each byte of the magic and
    /// of the mask as `\xHH`, so that no byte is a `:` of the format. Err
    /// where the name or the interpreter cannot go in the line.
    pub fn register_line(&self, name: &str, interpreter: &str, flags: &str) -> Result<String, String> {
        if name.is_empty() || name.contains([':', '\n', '\0', '/']) || name == "." || name == ".." {
            return Err(format!("the registration name {name:?} cannot go in a binfmt_misc line"));
        }
        if !interpreter.starts_with('/') || interpreter.contains([':', '\n', '\0']) {
            return Err(format!(
                "the interpreter path {interpreter:?} cannot go in a binfmt_misc line (it must be absolute, with no ':')"
            ));
        }
        if !flags.chars().all(|c| "POCF".contains(c)) {
            return Err(format!("the flags {flags:?} of a binfmt_misc line are not a set of P, O, C and F"));
        }
        let hex = |b: &[u8; 20]| b.iter().map(|x| format!("\\x{x:02x}")).collect::<String>();
        let line = format!(":{name}:M:0:{}:{}:{interpreter}:{flags}", hex(&self.magic), hex(&self.mask));
        if line.len() > MAX_LINE {
            return Err(format!("the binfmt_misc line for {interpreter:?} is longer than {MAX_LINE} bytes"));
        }
        Ok(line)
    }
}

#[cfg(test)]
mod tests;
