//! Made-up trees of `/proc` and `/sys`: no test reads its host.

use super::*;
use std::fs;
use std::path::PathBuf;

const V1_FLAGS: &str = "fpu lm";
const V2_FLAGS: &str = "fpu lm cx16 lahf_lm popcnt sse4_1 sse4_2 ssse3";
const V3_FLAGS: &str = "fpu lm cx16 lahf_lm popcnt sse4_1 sse4_2 ssse3 avx avx2 bmi1 bmi2 f16c fma abm movbe xsave";
const V4_EXTRA: &str = " avx512f avx512bw avx512cd avx512dq avx512vl";

struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> Tree {
        let d = std::env::temp_dir().join(format!("pod-hostprobe-facts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("proc/self")).unwrap();
        fs::create_dir_all(d.join("sys")).unwrap();
        Tree(d)
    }
    fn put(&self, rel: &str, body: &str) {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    fn roots(&self) -> Roots {
        Roots { proc: self.0.join("proc"), sys: self.0.join("sys") }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cpuinfo(flags: &str) -> String {
    format!("processor\t: 0\nmodel name\t: made up\nflags\t\t: {flags}\n\nprocessor\t: 1\nflags\t\t: other\n")
}

#[test]
fn the_level_follows_the_flags() {
    let v4 = format!("{V3_FLAGS}{V4_EXTRA}");
    let cases: &[(&str, Option<Level>)] = &[
        (V1_FLAGS, Some(Level::V1)),
        (V2_FLAGS, Some(Level::V2)),
        (V3_FLAGS, Some(Level::V3)),
        (&v4, Some(Level::V4)),
        // avx2 with no v2 base is still v1: each flag of a level counts.
        ("fpu lm avx2", Some(Level::V1)),
        // a flag short of v3 stays v2.
        (&V3_FLAGS.replace(" movbe", ""), Some(Level::V2)),
        // no `lm`: not x86-64.
        ("fpu cx16", None),
    ];
    for (flags, want) in cases {
        assert_eq!(Cpu::parse(&cpuinfo(flags)).level, *want, "{flags}");
    }
    // The flags of the first CPU only; the arm list is `Features`.
    let c = Cpu::parse(&cpuinfo(V2_FLAGS));
    assert!(c.has("cx16") && !c.has("other"));
    let arm = Cpu::parse("processor : 0\nFeatures : fp asimd\n");
    assert!(arm.has("asimd") && arm.level.is_none() && arm.read);
    assert!(!Cpu::parse("").read);
}

#[test]
fn a_virtio_disk_with_the_rotational_flag_is_marked() {
    let t = Tree::new("disk");
    t.put("sys/block/vda/queue/rotational", "1\n");
    t.put("sys/block/sda/queue/rotational", "1\n");
    t.put("sys/block/nvme0n1/queue/rotational", "0\n");
    t.put("sys/block/vdb/queue/rotational", "0\n");
    t.put("sys/block/odd/queue/rotational", "x\n");
    fs::create_dir_all(t.0.join("sys/block/nodev")).unwrap();
    let disks = Disk::read_all(&t.roots().sys);
    let names: Vec<&str> = disks.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["nvme0n1", "odd", "sda", "vda", "vdb"], "a disk with no flag file is not listed");
    let by = |n: &str| disks.iter().find(|d| d.name == n).unwrap();
    assert!(by("vda").rota_override());
    assert!(!by("sda").rota_override(), "a real rotational disk is not an override");
    assert!(!by("vdb").rota_override());
    assert_eq!(by("odd").rotational, None);
    assert_eq!(by("vda").row().value, "rotational, virtio (the flag can be a QEMU setting)");
    assert_eq!(by("sda").row().source, "/sys/block/sda/queue/rotational");
    // A device link that names virtio marks a disk of another name.
    let link = t.0.join("sys/block/xyz");
    fs::create_dir_all(link.join("queue")).unwrap();
    fs::write(link.join("queue/rotational"), "1").unwrap();
    std::os::unix::fs::symlink("../../devices/pci0000:00/virtio3", link.join("device")).unwrap();
    assert!(Disk::read_all(&t.roots().sys).iter().any(|d| d.name == "xyz" && d.rota_override()));
}

#[test]
fn the_command_line_gives_the_last_value() {
    let c = Cmdline::parse(Some("ro quiet pti=off fred=on fred=off nokaslr audit=0"));
    assert!(c.is("pti", "off") && c.is("fred", "off") && c.is("audit", "0"));
    assert_eq!(c.value("nokaslr"), Some(""));
    assert_eq!(c.value("mitigations"), None);
    assert_eq!(Cmdline::parse(None).value("pti"), None);
    let rows = Cmdline::parse(None).rows();
    assert!(rows.iter().all(|r| r.value == NOT_READ));
    let rows = c.rows();
    let row = |n: &str| rows.iter().find(|r| r.name == n).unwrap().value.clone();
    assert_eq!((row("cmdline.pti").as_str(), row("cmdline.mitigations").as_str()), ("off", "not set"));
}

#[test]
fn zswap_vulnerabilities_and_audit_read_from_the_tree() {
    let t = Tree::new("kernel");
    let p = "sys/module/zswap/parameters";
    t.put(&format!("{p}/enabled"), "Y\n");
    t.put(&format!("{p}/compressor"), "zstd\n");
    t.put(&format!("{p}/zpool"), "zsmalloc\n");
    let v = "sys/devices/system/cpu/vulnerabilities";
    t.put(&format!("{v}/meltdown"), "Mitigation: PTI\n");
    t.put(&format!("{v}/spec_rstack_overflow"), "Mitigation: Safe RET\n");
    t.put(&format!("{v}/tsa"), "Vulnerable\n");
    t.put("proc/self/loginuid", "4294967295");
    t.put("proc/cmdline", "ro audit=1\n");
    let f = read_at(&t.roots());
    assert_eq!(
        f.zswap,
        Zswap { present: true, enabled: Some(true), compressor: Some("zstd".into()), zpool: Some("zsmalloc".into()) }
    );
    let names: Vec<(&str, bool)> = f.vulnerabilities.iter().map(|v| (v.name.as_str(), v.mitigated())).collect();
    assert_eq!(names, [("meltdown", true), ("spec_rstack_overflow", true), ("tsa", false)]);
    assert_eq!(f.audit, Audit { compiled: true, cmdline: Some("1".into()), rules: None, rules_reason: None });
    let rows = f.rows();
    let row = |n: &str| rows.iter().find(|r| r.name == n).unwrap();
    assert_eq!(row("zswap.compressor").value, "zstd");
    assert_eq!(row("audit.rules").value, NOT_READ, "the count of audit rules is never a guess");
    assert_eq!(row("vuln.tsa").source, "/sys/devices/system/cpu/vulnerabilities/tsa");
    // An empty tree: nothing is invented.
    let e = Tree::new("empty");
    let f = read_at(&e.roots());
    assert_eq!((f.zswap.present, f.zswap.enabled, f.audit.compiled), (false, None, false));
    assert!(f.disks.is_empty() && f.vulnerabilities.is_empty());
    assert_eq!(f.rows().iter().find(|r| r.name == "zswap.enabled").unwrap().value, "no zswap");
    assert_eq!(f.rows().iter().find(|r| r.name == "cpu.level").unwrap().value, NOT_READ);
}

#[test]
fn the_pvm_readiness_lists_what_is_missing() {
    let t = Tree::new("pvm");
    let melt = "sys/devices/system/cpu/vulnerabilities/meltdown";
    let ok = "fpu lm fsgsbase rdtscp cx16";
    t.put("proc/cpuinfo", &cpuinfo(ok));
    t.put(melt, "Not affected\n");
    t.put("proc/cmdline", "ro\n");
    let r = read_at(&t.roots()).pvm();
    assert!(r.ready() && r.missing.is_empty(), "{}", r.reason());

    // Each missing flag is named.
    t.put("proc/cpuinfo", &cpuinfo("fpu lm cx16"));
    let r = read_at(&t.roots()).pvm();
    assert_eq!(r.missing, ["the CPU flag fsgsbase", "the CPU flag rdtscp"]);
    assert!(!r.ready() && r.reason().starts_with("kvm_pvm needs: the CPU flag fsgsbase; "));

    // KPTI needs pti=off, and pti=off alone then satisfies it.
    t.put("proc/cpuinfo", &cpuinfo(ok));
    t.put(melt, "Mitigation: PTI\n");
    let r = read_at(&t.roots()).pvm();
    assert_eq!(r.missing.len(), 1);
    assert!(r.missing[0].starts_with("pti=off"));
    t.put("proc/cmdline", "ro pti=off\n");
    assert!(read_at(&t.roots()).pvm().ready());

    // FRED needs fred=off.
    t.put("proc/cpuinfo", &cpuinfo(&format!("{ok} fred")));
    let r = read_at(&t.roots()).pvm();
    assert!(r.missing[0].starts_with("fred=off"));
    t.put("proc/cmdline", "ro pti=off fred=off\n");
    assert!(read_at(&t.roots()).pvm().ready());

    // A loaded module passes its own checks.
    t.put("proc/cpuinfo", &cpuinfo("fpu lm"));
    fs::create_dir_all(t.0.join("sys/module/kvm_pvm")).unwrap();
    let r = read_at(&t.roots()).pvm();
    assert!(r.ready() && r.reason() == "kvm_pvm is loaded");

    // A host that is not x86-64, and a host with no cpuinfo, are not ready.
    t.put("proc/cpuinfo", "processor : 0\nFeatures : fp\n");
    fs::remove_dir_all(t.0.join("sys/module/kvm_pvm")).unwrap();
    assert_eq!(read_at(&t.roots()).pvm().missing, ["the CPU is not x86-64"]);
    fs::remove_file(t.0.join("proc/cpuinfo")).unwrap();
    assert_eq!(read_at(&t.roots()).pvm().missing, ["/proc/cpuinfo was not read"]);
}

#[test]
fn the_rows_have_a_fixed_order_and_a_source() {
    let t = Tree::new("rows");
    t.put("proc/cpuinfo", &cpuinfo(V3_FLAGS));
    let rows = read_at(&t.roots()).rows();
    assert_eq!(rows[0].name, "cpu.level");
    assert_eq!(rows[0].value, "x86-64-v3");
    assert_eq!(rows.last().unwrap().name, "pvm.ready");
    assert!(rows.iter().all(|r| r.source.starts_with('/') || r.source.starts_with("audit")));
    assert!(rows.iter().any(|r| r.name == "cpu.flag.avx2" && r.value == "yes"));
}

/// One netlink message: the header and `body` bytes, padded to 4.
fn nl(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut m = ((16 + body.len()) as u32).to_ne_bytes().to_vec();
    m.extend_from_slice(&kind.to_ne_bytes());
    m.extend_from_slice(&[0; 10]);
    m.extend_from_slice(body);
    m.resize(m.len().next_multiple_of(4), 0);
    m
}

#[test]
fn audit_reply_counts_records_until_done() {
    use auditnl::{feed, request};
    let r = request();
    assert_eq!((u32::from_ne_bytes([r[0], r[1], r[2], r[3]]), u16::from_ne_bytes([r[4], r[5]])), (16, 1013));
    let mut n = 0;
    let mut one = nl(1013, &[1; 5]);
    one.extend(nl(1013, &[]));
    assert_eq!(feed(&one, &mut n), Ok(false));
    assert_eq!(feed(&nl(1013, &[7; 8]), &mut n), Ok(false));
    assert_eq!(n, 3);
    let mut last = nl(1013, &[]);
    last.extend(nl(3, &[0; 4]));
    last.extend(nl(1013, &[]));
    assert_eq!(feed(&last, &mut n), Ok(true), "stops at NLMSG_DONE");
    assert_eq!(n, 4);
    let mut none = 0;
    assert_eq!((feed(&nl(3, &[0; 4]), &mut none), none), (Ok(true), 0), "no rules");
    assert_eq!(feed(&[], &mut none), Ok(false));
}

#[test]
fn audit_reply_refuses_an_error_and_a_malformed_buffer() {
    use crate::sys::Errno;
    use auditnl::{Refusal, feed};
    let mut n = 0;
    let eperm = nl(2, &[(-1i32).to_ne_bytes().as_slice(), &[0; 16]].concat());
    assert_eq!(feed(&eperm, &mut n), Err(Refusal::Errno(Errno(1))));
    assert_eq!(Refusal::Errno(Errno(1)).text(), "EPERM");
    assert_eq!(feed(&nl(2, &[0; 20]), &mut n), Ok(false), "an acknowledgement is skipped");
    assert_eq!(feed(&nl(2, &[]), &mut n), Err(Refusal::Malformed), "a cut error message");
    let good = nl(1013, &[0; 8]);
    assert_eq!(feed(&good[..15], &mut n), Err(Refusal::Malformed), "a cut header");
    assert_eq!(feed(&good[..20], &mut n), Err(Refusal::Malformed), "a cut body");
    let mut short = good.clone();
    short[0..4].copy_from_slice(&8u32.to_ne_bytes());
    assert_eq!(feed(&short, &mut n), Err(Refusal::Malformed), "a length below the header");
    short[0..4].copy_from_slice(&u32::MAX.to_ne_bytes());
    assert_eq!(feed(&short, &mut n), Err(Refusal::Malformed), "a length past the buffer");
    assert_eq!(n, 0);
}

#[test]
fn audit_rows_keep_the_reason_and_never_guess() {
    let mut a = Audit::default();
    let row = |a: &Audit| a.rows().into_iter().find(|r| r.name == "audit.rules").unwrap();
    assert_eq!((row(&a).value.as_str(), row(&a).source.as_str()), (NOT_READ, "audit netlink (not asked)"));
    a.rules_reason = Some("EPERM".into());
    assert_eq!((row(&a).value.as_str(), row(&a).source.as_str()), (NOT_READ, "audit netlink: EPERM"));
    a.rules = Some(0);
    assert_eq!(row(&a).value, "0");
}
