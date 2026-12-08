//! One rule for each row of the table: its magic is an ELF header of its
//! own class, byte order and machine, and the text of qemu; it selects
//! itself and no other row; the registration line is the format of the
//! kernel.

use super::*;

/// The values of the script `qemu-binfmt-conf.sh` of qemu 8.2.2, as text.
const QEMU: [(&str, &str, &str); 9] = [
    (
        "x86_64",
        r"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x3e\x00",
        r"\xff\xff\xff\xff\xff\xfe\xfe\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff",
    ),
    (
        "i386",
        r"\x7fELF\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x03\x00",
        r"\xff\xff\xff\xff\xff\xfe\xfe\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff",
    ),
    (
        "aarch64",
        r"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\xb7\x00",
        r"\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff",
    ),
    (
        "arm",
        r"\x7fELF\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x28\x00",
        r"\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff",
    ),
    (
        "riscv64",
        r"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\xf3\x00",
        r"\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff",
    ),
    (
        "loongarch64",
        r"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x02\x01",
        r"\xff\xff\xff\xff\xff\xff\xff\xfc\x00\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff",
    ),
    (
        "ppc64le",
        r"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x15\x00",
        r"\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\x00",
    ),
    (
        "ppc64",
        r"\x7fELF\x02\x02\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x15",
        r"\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff",
    ),
    (
        "s390x",
        r"\x7fELF\x02\x02\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x16",
        r"\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff",
    ),
];

/// `\xHH` and plain characters to bytes, as the kernel reads a line.
fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'\\' && b.get(i + 1) == Some(&b'x') {
            out.push(u8::from_str_radix(&s[i + 2..i + 4], 16).unwrap());
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

#[test]
fn each_row_is_qemus_registration_and_its_own_elf_header() {
    assert_eq!(ARCHES.len(), QEMU.len());
    for a in &ARCHES {
        let (_, magic, mask) = QEMU.iter().find(|q| q.0 == a.qemu).expect(a.qemu);
        assert_eq!(a.magic.to_vec(), unescape(magic), "magic of {}", a.oci);
        assert_eq!(a.mask.to_vec(), unescape(mask), "mask of {}", a.oci);
        assert_eq!(a.magic[4], if a.class64 { 2 } else { 1 }, "class of {}", a.oci);
        assert_eq!(a.magic[5], if a.big_endian { 2 } else { 1 }, "byte order of {}", a.oci);
        let m = [a.magic[18], a.magic[19]];
        let machine = if a.big_endian { u16::from_be_bytes(m) } else { u16::from_le_bytes(m) };
        assert_eq!(machine, a.machine, "e_machine of {}", a.oci);
        assert_eq!(machine_for(a.oci), Some(a.machine), "{}", a.oci);
        assert_eq!(by_name(a.oci), Some(a));
        for alias in a.aliases {
            assert_eq!(by_name(alias), Some(a), "alias {alias}");
        }
        // A header of the row selects it and no other row: ppc64 and
        // ppc64le share the machine number and differ by the byte order.
        for b in &ARCHES {
            assert_eq!(b.selects(&a.magic), a == b, "{} against {}", a.oci, b.oci);
        }
        // ET_DYN (a PIE) and an OS ABI of GNU/Linux select it too.
        let mut pie = a.magic;
        pie[if a.big_endian { 17 } else { 16 }] = 3;
        assert!(a.selects(&pie), "a PIE of {}", a.oci);
        if a.mask[7] == 0 {
            pie[7] = 3;
            assert!(a.selects(&pie), "OS ABI 3 of {}", a.oci);
        }
        assert!(!a.selects(&a.magic[..19]), "a short header of {}", a.oci);
    }
    assert_eq!(by_name("mips64le"), None);
    assert_eq!(machine_for("nope"), None);
}

/// The row of the architecture of this binary has its machine number
/// ([`pod_hostprobe::binfmt::SELF_MACHINE`]) and selects its header: the
/// two values cannot drift.
#[test]
fn the_row_of_this_binary_selects_its_own_header() {
    let own: Vec<&Arch> = ARCHES.iter().filter(|a| a.selects(&pod_hostprobe::binfmt::SELF_HEADER)).collect();
    assert_eq!(own.len(), 1, "{own:?}");
    assert_eq!(own[0].machine, pod_hostprobe::binfmt::SELF_MACHINE);
}

#[test]
fn the_registration_line_is_the_kernels_format() {
    let rv = by_name("riscv64").unwrap();
    let line = rv.register_line("podvm-qemu-riscv64", "/usr/bin/qemu-riscv64-static", "POF").unwrap();
    let fields: Vec<&str> = line.split(':').collect();
    assert_eq!(fields.len(), 8, "{line}");
    assert_eq!(&fields[..4], ["", "podvm-qemu-riscv64", "M", "0"]);
    assert_eq!(unescape(fields[4]), rv.magic.to_vec());
    assert_eq!(unescape(fields[5]), rv.mask.to_vec());
    assert_eq!(&fields[6..], ["/usr/bin/qemu-riscv64-static", "POF"]);
    // Each refusal names the field.
    for (name, interp, flags, word) in [
        ("a:b", "/q", "F", "registration name"),
        ("a/b", "/q", "F", "registration name"),
        ("", "/q", "F", "registration name"),
        ("..", "/q", "F", "registration name"),
        ("n", "q", "F", "interpreter path"),
        ("n", "/q:r", "F", "interpreter path"),
        ("n", "/q\n", "F", "interpreter path"),
        ("n", "/q", "F:", "flags"),
        ("n", "/q", "X", "flags"),
    ] {
        let e = rv.register_line(name, interp, flags).unwrap_err();
        assert!(e.contains(word), "{name:?} {interp:?} {flags:?}: {e}");
    }
    let long = format!("/{}", "q".repeat(2000));
    assert!(rv.register_line("n", &long, "F").unwrap_err().contains("longer than 1920 bytes"));
}

/// The emulators of each row: qemu-user first and on each host, then r64m
/// (amd64 on an aarch64 host) and arm64emu-user (arm64, arm and 386 on an
/// x86_64 host).
#[test]
fn each_row_lists_its_emulators() {
    for a in &ARCHES {
        let q = &a.emulators[0];
        assert_eq!((q.name, q.kind), ("qemu-user", EmuKind::Binfmt { argv0_name: None }), "{}", a.oci);
        assert_eq!(q.program, format!("qemu-{}", a.qemu), "{}", a.oci);
        assert!(q.hosts.is_empty() && q.runs_on("riscv64") && q.registers(), "{}", a.oci);
        let others: Vec<&str> = a.emulators[1..].iter().map(|e| e.name).collect();
        let want: &[&str] = match a.oci {
            "amd64" => &["r64m"],
            "386" | "arm64" | "arm" => &["arm64emu-user"],
            _ => &[],
        };
        assert_eq!(others, want, "{}", a.oci);
    }
    let r64m = &by_name("amd64").unwrap().emulators[1];
    assert_eq!((r64m.program, r64m.hosts), ("r64m", &["aarch64"][..]));
    assert_eq!(r64m.kind, EmuKind::Binfmt { argv0_name: Some("r64m-binfmt") });
    assert!(r64m.runs_on("aarch64") && !r64m.runs_on("x86_64"));
    assert_eq!(r64m.argv0_name(), Some("r64m-binfmt"));
    for oci in ["arm64", "arm", "386"] {
        let e = &by_name(oci).unwrap().emulators[1];
        assert_eq!((e.program, e.hosts, e.kind), ("arm64chroot", &["x86_64"][..], EmuKind::OwnRoot), "{oci}");
        assert!(e.runs_on("x86_64") && !e.runs_on("aarch64") && !e.registers(), "{oci}");
        assert_eq!(e.argv0_name(), None, "{oci}");
    }
}

/// The registration line of r64m: the row of amd64, the interpreter named
/// `r64m-binfmt` and the flags `POF`.
#[test]
fn the_registration_line_of_r64m_names_its_interpreter() {
    let amd64 = by_name("amd64").unwrap();
    let r64m = &amd64.emulators[1];
    let line = amd64.register_line("podvm-r64m-x86_64", "/run/pod/r64m-binfmt", "POF").unwrap();
    let fields: Vec<&str> = line.split(':').collect();
    assert_eq!(&fields[..4], ["", "podvm-r64m-x86_64", "M", "0"]);
    assert_eq!(unescape(fields[4]), amd64.magic.to_vec());
    assert_eq!(&fields[6..], ["/run/pod/r64m-binfmt", "POF"]);
    assert!(fields[6].ends_with(r64m.argv0_name().unwrap()));
}
