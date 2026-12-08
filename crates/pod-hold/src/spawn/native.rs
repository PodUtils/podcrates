//! The check of the ABI of a program before its start.
//!
//! The filter refuses each system call of a different ABI with `ENOSYS`
//! ([`crate::filter`]): its numbers are not the numbers of the list. A
//! kernel runs some programs of a different ABI directly (x86_64 runs i386
//! and x32, aarch64 runs arm). Such a program gets `ENOSYS` from its first
//! call and dies (an x86_64 program under an i686 hold gets SIGSEGV). The
//! check refuses it before the fork, with a clear failure.

use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use pod_core::{Class, Failure};
use pod_hostprobe::binfmt::SELF_MACHINE;

use crate::failure;

/// `BINPRM_BUF_SIZE`: the bytes of a file that the kernel reads for its
/// format.
const HEAD: usize = 256;
/// `BINPRM_MAX_RECURSION`: the depth of `#!` interpreters of the kernel.
const DEPTH: usize = 4;

/// The family of an ELF machine: the machines that one kernel can run
/// directly, each with its own system call ABI.
fn family(machine: u16) -> u16 {
    match machine {
        // EM_386 and EM_X86_64.
        0x03 | 0x3e => 0x3e,
        // EM_ARM and EM_AARCH64.
        0x28 | 0xb7 => 0xb7,
        // EM_PPC and EM_PPC64.
        0x14 | 0x15 => 0x15,
        other => other,
    }
}

/// The machine and the class (true for `ELFCLASS64`) of an ELF header, or
/// `None` for a file that is not ELF.
fn elf_of(head: &[u8]) -> Option<(u16, bool)> {
    if head.len() < 20 || head[..4] != *b"\x7fELF" {
        return None;
    }
    let m = [head[18], head[19]];
    let machine = if head[5] == 2 { u16::from_be_bytes(m) } else { u16::from_le_bytes(m) };
    Some((machine, head[4] == 2))
}

/// The interpreter of a `#!` line, or `None`.
fn interpreter(head: &[u8]) -> Option<PathBuf> {
    let line = head.strip_prefix(b"#!")?;
    let line = &line[..line.iter().position(|&b| b == b'\n').unwrap_or(line.len())];
    let start = line.iter().position(|&b| b != b' ' && b != b'\t')?;
    let rest = &line[start..];
    let end = rest.iter().position(|&b| b == b' ' || b == b'\t').unwrap_or(rest.len());
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(&rest[..end])))
}

/// Refuse a program that the kernel would run with a system call ABI of
/// the family of this build that is not the ABI of this build. A file that
/// cannot be read, a format that is not ELF and an ELF of another family
/// (one for qemu-user, by `binfmt_misc`) go on: `execve` gives their
/// result.
pub(super) fn check(path: &Path) -> Result<(), Failure> {
    let mut path = path.to_path_buf();
    for _ in 0..DEPTH {
        let mut head = Vec::with_capacity(HEAD);
        let Ok(file) = std::fs::File::open(&path) else { return Ok(()) };
        if file.take(HEAD as u64).read_to_end(&mut head).is_err() {
            return Ok(());
        }
        if let Some((machine, class64)) = elf_of(&head) {
            let own = (SELF_MACHINE, cfg!(target_pointer_width = "64"));
            if family(machine) == family(SELF_MACHINE) && (machine, class64) != own {
                let bits = if class64 { 64 } else { 32 };
                return Err(failure::host(
                    Class::Unsupported,
                    format!(
                        "the program {path:?} is an ELF of {bits} bits with the machine {machine:#x}: \
                         the hold of this build stops only the system calls of the machine {SELF_MACHINE:#x} \
                         with {} bits. Use the build of the machine of the program",
                        if own.1 { 64 } else { 32 }
                    ),
                ));
            }
            return Ok(());
        }
        match interpreter(&head) {
            Some(next) => path = next,
            None => return Ok(()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use pod_hostprobe::binfmt::{SELF_HEADER, elf_header};

    use super::*;

    #[test]
    fn a_program_of_another_abi_of_this_family_is_refused() {
        let dir = std::env::temp_dir().join(format!("pod-hold-native-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let own = dir.join("own");
        std::fs::write(&own, SELF_HEADER).unwrap();
        assert!(check(&own).is_ok(), "the ABI of this build");
        // The other class of the same machine (i386 beside x86_64, x32,
        // arm beside aarch64 by its family).
        let other = dir.join("other");
        let class64 = cfg!(target_pointer_width = "64");
        std::fs::write(&other, elf_header(SELF_MACHINE, !class64, cfg!(target_endian = "big"))).unwrap();
        assert_eq!(check(&other).unwrap_err().class, Class::Unsupported);
        // A script runs its interpreter: the check reads the interpreter.
        let script = dir.join("script");
        std::fs::write(&script, format!("#!  {} -x\necho\n", other.display())).unwrap();
        assert_eq!(check(&script).unwrap_err().class, Class::Unsupported);
        // Another family goes to execve (qemu-user by binfmt_misc).
        let foreign = dir.join("foreign");
        let machine = if family(SELF_MACHINE) == 0x16 { 0xb7 } else { 0x16 };
        std::fs::write(&foreign, elf_header(machine, true, true)).unwrap();
        assert!(check(&foreign).is_ok());
        assert!(check(&dir.join("absent")).is_ok(), "execve gives the errno");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_families_join_the_abis_of_one_kernel() {
        assert_eq!(family(0x03), family(0x3e));
        assert_eq!(family(0x28), family(0xb7));
        assert_eq!(family(0x14), family(0x15));
        assert_ne!(family(0x03), family(0xb7));
    }
}
