//! The TCG lines and the VNC check of a Windows guest (PodUtils/podvm#755).

use std::path::Path;
use std::process::Command;

use pod_core::Class;

use super::*;
use crate::{Settings, scratch_dir};

fn plan(accel: Accel) -> Plan {
    Plan {
        emulator: "/usr/bin/qemu-system-x86_64".into(),
        accel,
        share: "/usr/share/qemu".into(),
        firmware_code: "/usr/share/edk2/OVMF_CODE.4m.fd".into(),
        firmware_vars: "/run/guest/vars.fd".into(),
        root: "/run/guest/run.qcow2".into(),
        mailbox: "/run/guest/mailbox.img".into(),
        serial: "/run/guest/serial.log".into(),
        monitor: "/run/guest/mon.sock".into(),
        memory_mib: 4096,
        cpus: 2,
        options: Options::default(),
        emu_args: Vec::new(),
    }
}

fn after<'a>(a: &'a [String], flag: &str) -> Vec<&'a str> {
    a.windows(2).filter(|w| w[0] == flag).map(|w| w[1].as_str()).collect()
}

#[test]
fn windows_tcg_takes_the_translation_cache_and_the_ram_line() {
    let a = argv(&plan(Accel::Tcg));
    assert_eq!(after(&a, "-accel"), ["tcg,thread=multi,tb-size=512"]);
    assert_eq!(after(&a, "-m"), ["4096"]);
    assert_eq!(after(&a, "-object"), ["memory-backend-ram,id=pod-guest.ram,size=4096M,share=off"]);
    assert_eq!(after(&a, "-machine"), ["memory-backend=pod-guest.ram"]);
}

#[test]
fn windows_kvm_takes_no_translation_cache_and_the_same_ram_line() {
    let a = argv(&plan(Accel::Kvm));
    assert_eq!(after(&a, "-accel"), ["kvm"]);
    assert!(!a.iter().any(|x| x.contains("tb-size")), "{a:?}");
    assert_eq!(after(&a, "-object"), ["memory-backend-ram,id=pod-guest.ram,size=4096M,share=off"]);
    // The size of the backend follows the memory of the plan.
    let mut p = plan(Accel::Kvm);
    p.memory_mib = 6144;
    assert_eq!(ram_argv(6144)[1], "memory-backend-ram,id=pod-guest.ram,size=6144M,share=off");
    assert_eq!(after(&argv(&p), "-object"), [ram_argv(6144)[1].as_str()]);
}

#[test]
fn windows_vnc_follows_the_options_of_the_build() {
    let with = "-display none\n-vnc <display>    shorthand for -display vnc=<display>\n";
    let without = "-display none\n-spice [port=port]\n";
    assert!(help_has_vnc(with));
    assert!(!help_has_vnc(without));
    assert!(!help_has_vnc("    -vnc is named in a sentence\n"));
    assert!(!has_vnc(Path::new("/nonexistent/qemu-system-x86_64")));
}

#[test]
fn windows_fit_vnc_removes_the_socket_only_where_the_build_has_no_vnc() {
    let mut p = plan(Accel::Tcg);
    assert_eq!(p.fit_vnc_to(false), None, "no socket: nothing to remove");
    p.options.vnc = Some("/run/guest/vnc.sock".into());
    assert_eq!(p.fit_vnc_to(true), None);
    assert!(after(&argv(&p), "-vnc") == ["unix:/run/guest/vnc.sock"]);
    let cause = p.fit_vnc_to(false).expect("a line of the cause");
    assert!(cause.contains("lists no -vnc") && cause.contains("qemu-system-x86_64"), "{cause}");
    assert!(after(&argv(&p), "-vnc").is_empty());
    assert!(!cause.contains('\n'));
}

/// The check before a spawn: a socket with an emulator that lists no
/// `-vnc` is refused with the cause; an emulator that lists it passes.
#[test]
fn windows_a_spawn_with_vnc_needs_an_emulator_that_lists_it() {
    use std::os::unix::fs::PermissionsExt;
    pod_testkit::need_tool!("/bin/sh");
    let s = Settings::new(std::env::temp_dir());
    let d = scratch_dir(&s, "vnc-help").expect("a scratch directory");
    // Both emulators are stand-ins: the QEMU of the host can list `-vnc`.
    let fake = d.join("fake-emulator");
    let bare = d.join("fake-emulator-no-vnc");
    std::fs::write(&fake, "#!/bin/sh\nprintf '%s\\n' '-display none' '-vnc <display>    shorthand'\n").unwrap();
    std::fs::write(&bare, "#!/bin/sh\nprintf '%s\\n' '-display none' '-spice [port=port]'\n").unwrap();
    for f in [&fake, &bare] {
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o700)).unwrap();
        // A file that a test thread just wrote can be busy (ETXTBSY) while
        // another thread forks: wait until it runs.
        let start = std::time::Instant::now();
        while !Command::new(f).status().is_ok_and(|st| st.success()) {
            assert!(start.elapsed() < std::time::Duration::from_secs(10), "the stand-in does not run");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    let mut p = plan(Accel::Tcg);
    assert!(vnc::check(&p).is_ok(), "no socket: no check");
    p.options.vnc = Some(d.join("vnc.sock"));
    p.emulator = bare;
    let e = vnc::check(&p).unwrap_err();
    assert_eq!(e.class, Class::Unavailable, "{e}");
    assert!(e.to_string().contains("lists no -vnc"), "{e}");
    p.emulator = fake;
    assert!(vnc::check(&p).is_ok());
    assert_eq!(p.fit_vnc(), None);
    assert!(p.options.vnc.is_some());
    let _ = std::fs::remove_dir_all(&d);
}
