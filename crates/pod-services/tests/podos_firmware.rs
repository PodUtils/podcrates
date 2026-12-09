//! The firmware members of the data archive of podos-qemu (PodUtils/podvm#748):
//! each member by its path, its SHA-256 and its length, in the form that
//! `pod_release::Tool` takes.

use pod_release::tool::{Asset, Pack, Tool};
use pod_services::Service;

fn qemu() -> &'static Service {
    pod_services::get("podos-qemu").expect("no service podos-qemu")
}

/// The fact names of each firmware member of a machine guest of podvm.
const FIRMWARE: [&str; 22] = [
    "qboot",
    "bios-256k",
    "bios-microvm",
    "linuxboot-dma",
    "kvmvapic",
    "pvh",
    "vgabios-stdvga",
    "vgabios-virtio",
    "efi-virtio",
    "edk2-x86-64-code",
    "edk2-i386-vars",
    "edk2-aarch64-code",
    "edk2-arm-vars",
    "edk2-riscv-code",
    "edk2-riscv-vars",
    "edk2-loongarch64-code",
    "edk2-loongarch64-vars",
    "opensbi-riscv64-generic-fw-dynamic",
    "slof",
    "vof",
    "vof-nvram",
    "s390-ccw",
];

/// The `Tool` of the firmware: the data archive and each member from the
/// facts.
fn firmware() -> Tool {
    let q = qemu();
    let e = q.endpoint("data").expect("no endpoint data");
    let url = format!("{}://{}{}", e.scheme(), e.host(), e.path().expect("no path"));
    let bytes = u64::try_from(q.int("data-bytes").expect("no data-bytes")).unwrap();
    let mut asset = Asset::archive("x86_64", &url, q.text("data-sha256").expect("no data-sha256"), bytes, Pack::TarGz);
    for name in FIRMWARE {
        let path = q.text(&format!("{name}-member")).unwrap_or_else(|| panic!("no {name}-member"));
        let sha = q.text(&format!("{name}-sha256")).unwrap_or_else(|| panic!("no {name}-sha256"));
        let len = q.int(&format!("{name}-bytes")).unwrap_or_else(|| panic!("no {name}-bytes"));
        // The store names a member without the leading `./` of the archive.
        let path = path.strip_prefix("./").unwrap_or(path);
        asset = asset.member_sized(path, sha, u64::try_from(len).unwrap());
    }
    Tool::new("podos-qemu-firmware", q.text("version").expect("no version")).asset(asset)
}

/// Each firmware member has a path under `./share/qemu/`, 64 lowercase hex
/// digits and a length, and no member is pinned twice.
#[test]
fn each_firmware_member_of_podos_qemu_has_a_path_a_sha256_and_a_length() {
    let q = qemu();
    let mut seen = Vec::new();
    for name in FIRMWARE {
        let path = q.text(&format!("{name}-member")).unwrap_or_else(|| panic!("no {name}-member"));
        assert!(path.starts_with("./share/qemu/") && !path[13..].contains('/'), "{name}: {path}");
        assert!(!seen.contains(&path), "{name}: {path} twice");
        seen.push(path);
        let sha = q.text(&format!("{name}-sha256")).unwrap_or_else(|| panic!("no {name}-sha256"));
        assert!(sha.len() == 64 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{name}: {sha}");
        assert!(q.int(&format!("{name}-bytes")).is_some_and(|b| b > 0), "{name}");
    }
    assert_eq!(q.text("bios-256k-sha256"), Some("ae6f6aa973aaccc143f57aa960fb035fd9de4daee4ad0cd713322f8c259e7650"));
}

/// The facts build a `Tool` of the firmware that `pod_release` accepts, and
/// the members hold their lengths for `Tool::cached`.
#[test]
fn pod_release_builds_the_firmware_tool_by_member_from_the_facts() {
    let tool = firmware();
    tool.check().expect("the pins of the firmware");
    let assets = tool.of_arch("x86_64");
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].members.len(), FIRMWARE.len());
    assert!(assets[0].members.iter().any(|m| m.path == "share/qemu/s390-ccw.img"));
    assert!(assets[0].members.iter().all(|m| m.bytes.is_some()));
}
