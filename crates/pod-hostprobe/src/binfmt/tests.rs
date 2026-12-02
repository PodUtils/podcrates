use super::*;

/// The text of `/proc/sys/fs/binfmt_misc/NAME` for the ppc64le line of
/// qemu 8.2.2 (`qemu-binfmt-conf.sh`): the high byte of the machine is free.
const PPC64LE: &str = "enabled\ninterpreter /usr/bin/qemu-ppc64le-static\nflags: POCF\noffset 0\n\
                       magic 7f454c4602010100000000000000000002001500\n\
                       mask ffffffffffffff00fffffffffffffffffeffff00\n";

/// The same for the ppc64 line: big endian, so the machine is `00 15`.
const PPC64: &str = "enabled\ninterpreter /usr/bin/qemu-ppc64-static\nflags: POC\noffset 0\n\
                     magic 7f454c4602020100000000000000000000020015\n\
                     mask ffffffffffffff00ffffffffffffffffffffffff\n";

fn reg(text: &str) -> Registration {
    parse("r".to_string(), text)
}

#[test]
fn an_elf_header_is_the_magic_of_qemu() {
    // `readelf -h` gives 0xb7 for an aarch64 ELF file and 0x3e for x86-64.
    let arm64 = elf_header(0xb7, true, false);
    assert_eq!(&arm64[..8], b"\x7fELF\x02\x01\x01\x00");
    assert_eq!(&arm64[16..], [2, 0, 0xb7, 0]);
    let ppc64 = elf_header(21, true, true);
    assert_eq!(&ppc64[4..6], [2, 2]);
    assert_eq!(&ppc64[16..], [0, 2, 0, 0x15]);
    assert_eq!(elf_header(3, false, false)[4], 1);
    assert!(ppc64[8..16].iter().all(|b| *b == 0));
}

#[test]
fn the_header_of_this_binary_is_its_own_machine_class_and_byte_order() {
    let h = SELF_HEADER;
    assert_eq!(h[4], if cfg!(target_pointer_width = "64") { 2 } else { 1 });
    assert_eq!(h[5], if cfg!(target_endian = "big") { 2 } else { 1 });
    assert_eq!(machine_of(0, &h), Some(SELF_MACHINE));
    // The header of the binary itself (`/proc/self/exe`) selects the same
    // registration: a registration of qemu frees the OS ABI and the low bit
    // of `e_type` (a PIE is `ET_DYN`).
    let mut exe = [0u8; 20];
    std::fs::File::open("/proc/self/exe").and_then(|mut f| f.read_exact(&mut exe)).unwrap();
    assert_eq!(&exe[..7], &h[..7], "the class and the byte order of this binary");
    assert_eq!(&exe[18..], &h[18..], "the machine of this binary");
}

#[test]
fn a_registration_reads_its_machine_in_its_own_byte_order() {
    let le = reg(PPC64LE);
    assert!(le.enabled && le.fix_binary);
    assert_eq!(le.interpreter, "/usr/bin/qemu-ppc64le-static");
    assert_eq!(le.machine, Some(21));
    let be = reg(PPC64);
    assert!(be.enabled && !be.fix_binary);
    assert_eq!(be.machine, Some(21), "the big-endian magic gives 21, not 0x1500");
    // A magic that starts after byte 18 does not select on the machine.
    let late = reg("enabled\ninterpreter /q\nflags: F\noffset 19\nmagic 15\n");
    assert_eq!(late.machine, None);
}

#[test]
fn a_ppc64le_registration_does_not_serve_a_ppc64_image() {
    let ppc64le = elf_header(21, true, false);
    let ppc64 = elf_header(21, true, true);
    assert!(reg(PPC64LE).selects(&ppc64le));
    assert!(!reg(PPC64LE).selects(&ppc64));
    assert!(reg(PPC64).selects(&ppc64));
    assert!(!reg(PPC64).selects(&ppc64le));
    // A PIE (`ET_DYN`) with the OS ABI of GNU/Linux is selected too.
    let mut pie = ppc64le;
    pie[16] = 3;
    pie[7] = 3;
    assert!(reg(PPC64LE).selects(&pie));
}

#[test]
fn a_registration_matches_by_the_rule_of_the_kernel() {
    // No mask: the magic alone, byte for byte.
    let bare = reg("enabled\ninterpreter /q\nflags: F\noffset 0\nmagic 7f454c460201010000000000000000000200f300\n");
    assert_eq!(bare.mask, vec![0xff; 20]);
    assert!(bare.selects(&elf_header(0xf3, true, false)));
    assert!(!bare.selects(&elf_header(0xb7, true, false)));
    // A header shorter than the magic: a byte past it matches only where
    // the mask frees it.
    let ppc64le = elf_header(21, true, false);
    assert!(!reg(PPC64LE).selects(&ppc64le[..18]));
    assert!(reg(PPC64LE).selects(&ppc64le[..19]), "the mask frees the last byte");
    let free_tail = reg("enabled\noffset 0\nmagic 7f454c4600\nmask ffffffff00\n");
    assert!(free_tail.selects(b"\x7fELF"));
    // An offset moves the magic.
    let at2 = reg("enabled\noffset 2\nmagic 4c46\n");
    assert!(at2.selects(b"\x7fELF") && !at2.selects(b"ELF"));
    // A registration by extension, a broken magic and a broken offset
    // select nothing.
    for text in [
        "enabled\ninterpreter /q\nflags: \nextension .jar\n",
        "enabled\nmagic 7f4\n",
        "enabled\nmagic 7fzz\n",
        "enabled\noffset x\nmagic 7f\n",
    ] {
        assert!(!reg(text).selects(b"\x7fELF\x02\x01\x01"), "{text}");
    }
}

#[test]
fn a_named_directory_gives_its_registrations_in_the_order_of_the_names() {
    let d = std::env::temp_dir().join(format!("pod-hostprobe-binfmt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("status"), "enabled\n").unwrap();
    std::fs::write(d.join("register"), "").unwrap();
    std::fs::write(d.join("qemu-ppc64le"), PPC64LE).unwrap();
    std::fs::write(d.join("qemu-ppc64"), PPC64).unwrap();
    std::fs::write(d.join("off"), PPC64LE.replace("enabled", "disabled")).unwrap();
    let names: Vec<String> = registrations_in(&d).into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["qemu-ppc64", "qemu-ppc64le"]);
    let (found, enabled) = find_for_header(&d, &elf_header(21, true, false));
    assert_eq!(enabled, 2);
    let r = found.unwrap();
    assert_eq!((r.name.as_str(), r.fix_binary, r.machine), ("qemu-ppc64le", true, Some(21)));
    let (found, _) = find_for_header(&d, &elf_header(21, true, true));
    assert_eq!(found.map(|r| r.name).as_deref(), Some("qemu-ppc64"));
    assert!(find_for_header(&d, &elf_header(0x16, true, true)).0.is_none());
    assert_eq!(find_for_header(&d.join("absent"), &SELF_HEADER), (None, 0));
    let _ = std::fs::remove_dir_all(&d);
}

/// Reads the real `/proc/sys/fs/binfmt_misc` where it is mounted and
/// asserts only what is true either way. A test that required a
/// registration would be a test about this machine and not about the crate.
#[test]
fn reading_the_registrations_is_never_a_panic() {
    for r in registrations() {
        assert!(!r.name.is_empty());
        assert!(r.enabled, "registrations() returns only enabled ones");
        assert_eq!(r.mask.len(), r.magic.len());
    }
}
