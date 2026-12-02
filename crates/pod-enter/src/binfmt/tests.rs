use super::*;

#[test]
fn the_host_architecture_needs_no_interpreter() {
    assert!(matches!(support_for("amd64", "amd64"), Support::Native));
}

#[test]
fn an_architecture_podvm_cannot_name_says_so_rather_than_guessing() {
    let s = support_for("nosucharch", "amd64");
    match s {
        Support::None { why } => assert!(why.contains("no ELF header is known"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_alias_of_the_host_architecture_is_native() {
    assert!(matches!(support_for("aarch64", "arm64"), Support::Native));
    assert!(!matches!(support_for("ppc64", "ppc64le"), Support::Native));
}

#[test]
fn the_elf_machine_numbers_are_the_specifications() {
    // `readelf -h` prints 0xb7 for an aarch64 ELF file and 0x3e for
    // x86-64.
    assert_eq!(machine_for("arm64"), Some(0xb7));
    assert_eq!(machine_for("amd64"), Some(0x3e));
    assert_eq!(machine_for("riscv64"), Some(0xf3));
    assert_eq!(machine_for("nope"), None);
}

/// Reads the real `/proc/sys/fs/binfmt_misc` where it is mounted, and
/// checks only what is true in each case. A test that needs a
/// registration would test the configuration of the machine, not the
/// code.
#[test]
fn a_missing_binfmt_directory_is_reported_and_not_a_panic() {
    let s = support_for("arm64", "amd64");
    match s {
        Support::None { why } => {
            assert!(!why.is_empty(), "a refusal with no reason");
        }
        Support::Interpreter(r) | Support::InterpreterNeedsCopyIn(r) => {
            assert!(!r.interpreter.is_empty());
            assert_eq!(r.machine, Some(0xb7));
        }
        Support::Native => panic!("arm64 is not amd64"),
    }
}

/// A ppc64le registration does not serve a ppc64 image: the two share the
/// machine number 21 and differ by the byte order of the header.
#[test]
fn a_named_directory_serves_the_architecture_whose_header_it_selects() {
    let d = std::env::temp_dir().join(format!("pod-enter-binfmt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("qemu-ppc64le"),
        "enabled\ninterpreter /usr/bin/qemu-ppc64le-static\nflags: POCF\noffset 0\n\
         magic 7f454c4602010100000000000000000002001500\nmask ffffffffffffff00fffffffffffffffffeffff00\n",
    )
    .unwrap();
    std::fs::write(
        d.join("qemu-s390x"),
        "enabled\ninterpreter /usr/bin/qemu-s390x\nflags: \noffset 0\n\
         magic 7f454c4602020100000000000000000000020016\nmask ffffffffffffff00ffffffffffffffffffffffff\n",
    )
    .unwrap();
    match support_in(&d, "ppc64le", "amd64") {
        Support::Interpreter(r) => assert_eq!(r.name, "qemu-ppc64le"),
        other => panic!("{other:?}"),
    }
    match support_in(&d, "ppc64", "amd64") {
        Support::None { why } => {
            assert!(why.contains("selects the ELF header of ppc64 (machine 0x15, 64-bit, big endian)"), "{why}");
            assert!(why.contains("2 registration(s) are enabled"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(support_in(&d, "s390x", "amd64"), Support::InterpreterNeedsCopyIn(_)));
    match support_in(&d.join("absent"), "s390x", "amd64") {
        Support::None { why } => assert!(why.contains("absent is not mounted"), "{why}"),
        other => panic!("{other:?}"),
    }
    let _ = std::fs::remove_dir_all(&d);
}
