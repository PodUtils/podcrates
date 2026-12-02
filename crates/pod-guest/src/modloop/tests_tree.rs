//! The closure over the texts of a module tree and the reader of a
//! compressed module (PodUtils/podvm#697).

use std::io::Write;

use pod_core::Class;

use super::*;

/// A tree of a distribution kernel: the drivers of a guest of podvm, with
/// a module of each suffix.
const DEP: &str = "kernel/drivers/virtio/virtio_pci.ko.zst: kernel/drivers/virtio/virtio_pci_modern_dev.ko.zst
kernel/drivers/virtio/virtio_pci_modern_dev.ko.zst:
kernel/drivers/block/virtio_blk.ko.xz:
kernel/fs/ext4/ext4.ko.gz: kernel/fs/jbd2/jbd2.ko.gz kernel/fs/mbcache.ko kernel/lib/crc16.ko
kernel/fs/jbd2/jbd2.ko.gz:
kernel/fs/mbcache.ko:
kernel/lib/crc16.ko:
kernel/net/9p/9pnet_virtio.ko: kernel/net/9p/9pnet.ko
kernel/net/9p/9pnet.ko:
kernel/fs/9p/9p.ko: kernel/fs/netfs/netfs.ko kernel/net/9p/9pnet.ko
kernel/fs/netfs/netfs.ko:
";

const BUILTIN: &str = "kernel/drivers/char/virtio_console.ko\nkernel/drivers/tty/serial/8250/8250.ko\n";

const CONFIG: &str = "# comment
CONFIG_OVERLAY_FS=y
# CONFIG_VIRTIO_NET is not set
CONFIG_CRYPTO_CRC32C=m
CONFIG_SERIAL_8250_CONSOLE=y
";

const ROOT: &str = "the root disk";

fn wants(names: &[&str]) -> Vec<Want> {
    names.iter().map(|n| Want::need(n, ROOT)).collect()
}

fn paths(c: &Closure) -> Vec<&str> {
    c.load.iter().map(|l| l.path.as_str()).collect()
}

/// One row of the table: the drivers, then what each part of the closure
/// must be.
struct Row {
    what: &'static str,
    names: &'static [&'static str],
    load: &'static [&'static str],
    builtin: &'static [&'static str],
    missing: &'static [&'static str],
}

const TABLE: &[Row] = &[
    Row {
        what: "a module of .ko.zst with its dependency first",
        names: &["virtio_pci"],
        load: &["kernel/drivers/virtio/virtio_pci_modern_dev.ko.zst", "kernel/drivers/virtio/virtio_pci.ko.zst"],
        builtin: &[],
        missing: &[],
    },
    Row {
        what: "a module of .ko.xz",
        names: &["virtio_blk"],
        load: &["kernel/drivers/block/virtio_blk.ko.xz"],
        builtin: &[],
        missing: &[],
    },
    Row {
        what: "a module of .ko.gz with dependencies of .ko.gz and .ko, from the end of the line",
        names: &["ext4"],
        load: &[
            "kernel/lib/crc16.ko",
            "kernel/fs/mbcache.ko",
            "kernel/fs/jbd2/jbd2.ko.gz",
            "kernel/fs/ext4/ext4.ko.gz",
        ],
        builtin: &[],
        missing: &[],
    },
    Row {
        what: "a shared dependency comes once",
        names: &["9pnet_virtio", "9p"],
        load: &[
            "kernel/net/9p/9pnet.ko",
            "kernel/net/9p/9pnet_virtio.ko",
            "kernel/fs/netfs/netfs.ko",
            "kernel/fs/9p/9p.ko",
        ],
        builtin: &[],
        missing: &[],
    },
    Row {
        what: "built in by modules.builtin and by =y",
        names: &["virtio_console", "overlay", "8250"],
        load: &[],
        builtin: &["virtio_console", "overlay", "8250"],
        missing: &[],
    },
    Row {
        what: "missing: not set, =m with no file, no symbol",
        names: &["virtio_net", "crc32c_generic", "wire-guard"],
        load: &[],
        builtin: &[],
        missing: &[
            "virtio_net (CONFIG_VIRTIO_NET is not set) for the root disk",
            "crc32c_generic (CONFIG_CRYPTO_CRC32C=m) for the root disk",
            "wire_guard for the root disk",
        ],
    },
];

#[test]
fn the_table_of_drivers_gives_each_closure() {
    let tree = Tree::parse(DEP, Some(BUILTIN), Some(CONFIG)).unwrap();
    for row in TABLE {
        let c = tree.closure(&wants(row.names)).unwrap();
        assert_eq!(paths(&c), row.load, "{}: the load", row.what);
        assert_eq!(c.builtin, row.builtin, "{}: built in", row.what);
        let missing: Vec<String> = c.missing.iter().map(ToString::to_string).collect();
        assert_eq!(missing, row.missing, "{}: missing", row.what);
    }
}

#[test]
fn the_whole_list_of_podvm_gives_one_ordered_set() {
    let names = ["virtio_pci", "virtio_blk", "ext4", "overlay", "9p", "virtio_console", "crc32c_generic"];
    let c = closure(DEP, Some(BUILTIN), Some(CONFIG), &wants(&names)).unwrap();
    assert_eq!(c.load.len(), 10, "{c:?}");
    assert_eq!(c.load[0].name, "virtio_pci_modern_dev");
    assert_eq!(c.builtin, ["overlay", "virtio_console"]);
    assert_eq!(c.missing.len(), 1);
    assert_eq!(c.missing[0].symbol.as_deref(), Some("CRYPTO_CRC32C"));
    assert_eq!(c.missing[0].config.as_deref(), Some("m"));
}

#[test]
fn a_missing_driver_names_each_thing_that_needs_it_once() {
    let tree = Tree::parse(DEP, None, None).unwrap();
    let list =
        [Want::need("virtio_net", "the network"), Want::need("virtio-net", "-p"), Want::need("virtio_net", "-p")];
    let c = tree.closure(&list).unwrap();
    assert_eq!(c.missing.len(), 1);
    assert_eq!(c.missing[0].by, ["the network", "-p"]);
    assert_eq!(c.missing[0].config, None, "no config was given");
    assert_eq!(c.missing[0].to_string(), "virtio_net (CONFIG_VIRTIO_NET) for the network and -p");
}

#[test]
fn an_optional_driver_loads_when_it_is_a_module_and_is_never_missing() {
    let tree = Tree::parse(DEP, None, Some(CONFIG)).unwrap();
    let list = [Want::optional("crc16", ROOT), Want::optional("virtio_net", ROOT)];
    let c = tree.closure(&list).unwrap();
    assert_eq!(paths(&c), ["kernel/lib/crc16.ko"]);
    assert!(c.missing.is_empty(), "{c:?}");
}

#[test]
fn a_symbol_of_the_caller_decides_built_in() {
    let tree = Tree::parse(DEP, None, Some("CONFIG_WIREGUARD=y\n")).unwrap();
    assert_eq!(tree.have("wireguard"), Have::Missing);
    let c = tree.closure(&[Want::need("wireguard", ROOT).with_symbol("WIREGUARD")]).unwrap();
    assert_eq!(c.builtin, ["wireguard"]);
    assert_eq!(tree.have("ext4"), Have::Module("kernel/fs/ext4/ext4.ko.gz".into()));
    assert_eq!(tree.config("SERIAL_8250_CONSOLE"), Some("n"));
    assert_eq!(Tree::parse(DEP, None, None).unwrap().config("EXT4_FS"), None);
}

#[test]
fn a_loop_in_modules_dep_is_refused() {
    let dep = "kernel/a.ko.zst: kernel/b.ko.xz\nkernel/b.ko.xz: kernel/a.ko.zst\n";
    let e = closure(dep, None, None, &wants(&["a"])).unwrap_err();
    assert!(matches!(&e, Fault::Loop(p) if p == "kernel/a.ko.zst"), "{e}");
    assert_eq!(e.failure().class, Class::Protocol);
    // The texts parse: only the closure through the loop fails.
    assert!(closure(dep, None, None, &[]).unwrap().load.is_empty());
}

#[test]
fn a_path_out_of_the_release_is_refused() {
    let e = Tree::parse("../../etc/x.ko:\n", None, None).unwrap_err();
    assert!(matches!(e, Fault::Path(_)), "{e}");
}

/// The text of each module of the tests.
const BODY: &[u8] = b"module kernel/fs/ext4/ext4.ko";

/// `BODY` as `xz --check=crc32 --lzma2=dict=1MiB` gives it, the form of
/// Kbuild.
const BODY_XZ_CRC32: &[u8] = &[
    0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00, 0x00, 0x01, 0x69, 0x22, 0xde, 0x36, 0x02, 0x00, 0x21, 0x01, 0x10, 0x00, 0x00,
    0x00, 0xa8, 0x70, 0x8e, 0x86, 0x01, 0x00, 0x1c, 0x6d, 0x6f, 0x64, 0x75, 0x6c, 0x65, 0x20, 0x6b, 0x65, 0x72, 0x6e,
    0x65, 0x6c, 0x2f, 0x66, 0x73, 0x2f, 0x65, 0x78, 0x74, 0x34, 0x2f, 0x65, 0x78, 0x74, 0x34, 0x2e, 0x6b, 0x6f, 0x00,
    0x00, 0x00, 0x00, 0x2f, 0xd8, 0xba, 0x6a, 0x00, 0x01, 0x31, 0x1d, 0x40, 0xde, 0xdd, 0x85, 0x90, 0x42, 0x99, 0x0d,
    0x01, 0x00, 0x00, 0x00, 0x00, 0x01, 0x59, 0x5a,
];

/// `BODY` as `xz --check=crc64` gives it, the default of `xz`.
const BODY_XZ_CRC64: &[u8] = &[
    0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00, 0x00, 0x04, 0xe6, 0xd6, 0xb4, 0x46, 0x02, 0x00, 0x21, 0x01, 0x10, 0x00, 0x00,
    0x00, 0xa8, 0x70, 0x8e, 0x86, 0x01, 0x00, 0x1c, 0x6d, 0x6f, 0x64, 0x75, 0x6c, 0x65, 0x20, 0x6b, 0x65, 0x72, 0x6e,
    0x65, 0x6c, 0x2f, 0x66, 0x73, 0x2f, 0x65, 0x78, 0x74, 0x34, 0x2f, 0x65, 0x78, 0x74, 0x34, 0x2e, 0x6b, 0x6f, 0x00,
    0x00, 0x00, 0x00, 0x51, 0xbe, 0x78, 0x2e, 0xb6, 0xb1, 0xec, 0x00, 0x00, 0x01, 0x35, 0x1d, 0x44, 0x1b, 0xb1, 0xe1,
    0x1f, 0xb6, 0xf3, 0x7d, 0x01, 0x00, 0x00, 0x00, 0x00, 0x04, 0x59, 0x5a,
];

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

fn zst(bytes: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(bytes, ruzstd::encoding::CompressionLevel::Fastest)
}

#[test]
fn each_suffix_reads_back_the_module() {
    let dir = std::env::temp_dir().join(format!("pod-guest-modtree-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = [
        ("ext4.ko", BODY.to_vec()),
        ("ext4.ko.gz", gz(BODY)),
        ("ext4.ko.xz", BODY_XZ_CRC32.to_vec()),
        ("crc64.ko.xz", BODY_XZ_CRC64.to_vec()),
        ("ext4.ko.zst", zst(BODY)),
    ];
    for (name, bytes) in files {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(read_module(&path).unwrap(), BODY, "{name}");
    }
    let e = read_module(&dir.join("absent.ko")).unwrap_err();
    assert_eq!(e.class, Class::NotFound, "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_module_over_its_ceiling_is_refused_each_way() {
    let big = vec![0u8; 4096];
    for (name, raw) in [("a.ko", big.clone()), ("a.ko.gz", gz(&big)), ("a.ko.zst", zst(&big))] {
        let e = decompress(name, raw, 4095).unwrap_err();
        assert_eq!(e, Fault::ModuleTooLarge { path: name.into(), limit: 4095 }, "{name}");
        assert_eq!(e.failure().class, Class::Policy);
    }
    assert_eq!(decompress("a.ko.gz", gz(&big), 4096).unwrap().len(), 4096);
    let dir = std::env::temp_dir().join(format!("pod-guest-modbig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("big.ko.gz");
    std::fs::write(&path, gz(&big)).unwrap();
    let e = read_module_within(&path, 16).unwrap_err();
    assert!(matches!(fault(&e), Some(Fault::ModuleTooLarge { limit: 16, .. })), "the file itself: {e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_module_that_does_not_decompress_is_named() {
    for name in ["a.ko.gz", "a.ko.xz", "a.ko.zst"] {
        let e = decompress(name, b"not compressed".to_vec(), 1 << 20).unwrap_err();
        assert!(matches!(&e, Fault::Module { path, .. } if path == name), "{name}: {e}");
        assert!(e.failure().text().starts_with(&format!("modules: {name}: the module does not decompress")));
    }
}
