//! The config of a standalone kernel file: a bzImage with each payload, an
//! arm64 Image, a kernel with no IKCONFIG, and the refusals.

use std::io::Write;

use pod_core::Class;

use super::*;

/// The IKCONFIG blob of the native x86_64 kernel of podos (Linux 7.3.7):
/// the bytes between the marks, as the kernel file has them.
const NATIVE_X86: &[u8] = include_bytes!("fixtures/native-x86_64.ikcfg.gz");
/// An xz payload (x86 filter) with the marks, a gzip blob of [`SMALL`] and
/// zero bytes around them.
const SMALL_XZ: &[u8] = include_bytes!("fixtures/small.ikcfg.xz");
const SMALL: &str = "CONFIG_9P_FS=y\nCONFIG_MODULES=y\n# CONFIG_VIRTIO_FS is not set\nCONFIG_EROFS_FS=m\n";

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

/// Zero bytes, the start mark, `blob`, the end mark, zero bytes.
fn marked(blob: &[u8]) -> Vec<u8> {
    let mut v = vec![0u8; 64];
    v.extend_from_slice(b"IKCFG_ST");
    v.extend_from_slice(blob);
    v.extend_from_slice(b"IKCFG_ED");
    v.extend_from_slice(&[0u8; 64]);
    v
}

/// A zstd frame of one raw block: the decoder needs no table.
fn zstd_raw(data: &[u8]) -> Vec<u8> {
    let mut v = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x00];
    let header = ((data.len() as u32) << 3) | 1;
    v.extend_from_slice(&header.to_le_bytes()[..3]);
    v.extend_from_slice(data);
    v
}

/// A bzImage of the boot protocol 2.15 with `payload` at its offset.
fn bzimage(payload: &[u8]) -> Vec<u8> {
    let sects = 4usize;
    let offset = 0x40usize;
    let mut v = vec![0u8; (sects + 1) * 512 + offset];
    v[0] = b'M';
    v[1] = b'Z';
    v[0x1f1] = sects as u8;
    v[0x202..0x206].copy_from_slice(b"HdrS");
    v[0x206..0x208].copy_from_slice(&0x020fu16.to_le_bytes());
    v[0x248..0x24c].copy_from_slice(&(offset as u32).to_le_bytes());
    v[0x24c..0x250].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    v.extend_from_slice(payload);
    v
}

fn config(kernel: &[u8]) -> Option<String> {
    kernel_config(kernel).unwrap()
}

#[test]
fn a_bzimage_of_each_payload_gives_its_config() {
    let plain = marked(&gzip(SMALL.as_bytes()));
    let mut gz_tail = gzip(&plain);
    gz_tail.extend_from_slice(&[0x40, 0x42, 0x0f, 0]); // the size that the kernel appends
    for (what, payload) in [("gzip", gz_tail), ("xz", SMALL_XZ.to_vec()), ("zstd", zstd_raw(&plain))] {
        assert_eq!(config(&bzimage(&payload)).as_deref(), Some(SMALL), "{what}");
    }
}

#[test]
fn an_image_and_a_compressed_kernel_give_their_config() {
    let raw = marked(&gzip(SMALL.as_bytes()));
    let mut image = vec![b'M', b'Z', 0x40, 0xfa];
    image.resize(0x38, 0);
    image.extend_from_slice(b"ARM\x64");
    image.extend_from_slice(&raw);
    assert_eq!(config(&image).as_deref(), Some(SMALL), "arm64 Image");
    assert_eq!(config(&gzip(&image)).as_deref(), Some(SMALL), "Image.gz");
    assert_eq!(config(&raw).as_deref(), Some(SMALL), "a kernel as it is");
}

#[test]
fn the_native_kernel_blob_gives_the_symbols_of_the_ask() {
    let kernel = bzimage(&gzip(&marked(NATIVE_X86)));
    let text = config(&kernel).expect("IKCONFIG");
    for line in [
        "CONFIG_9P_FS=y",
        "CONFIG_NET_9P_VIRTIO=y",
        "CONFIG_VIRTIO_FS=y",
        "CONFIG_OVERLAY_FS=y",
        "CONFIG_MODULES=y",
        "CONFIG_IKCONFIG=y",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}");
    }
    let tree = Tree::from_config(&text);
    for (name, have) in tree.guest_drivers() {
        assert_eq!(have, Have::Builtin, "{name}");
    }
}

#[test]
fn a_kernel_with_no_ikconfig_gives_none() {
    let plain = vec![7u8; 4096];
    assert_eq!(config(&plain), None);
    assert_eq!(config(&bzimage(&gzip(&plain))), None);
    assert_eq!(config(&[]), None);
}

#[test]
fn a_mark_in_other_data_does_not_hide_the_blob() {
    let mut kernel = b"text IKCFG_ST text".to_vec();
    kernel.extend_from_slice(&marked(&gzip(SMALL.as_bytes())));
    assert_eq!(config(&kernel).as_deref(), Some(SMALL));
}

fn refused(kernel: &[u8]) -> String {
    let f = kernel_config(kernel).expect_err("a refusal");
    assert!(matches!(f, Fault::Kernel { .. }), "{f}");
    assert_eq!(f.clone().failure().class(), Class::Protocol);
    f.to_string()
}

#[test]
fn a_blob_cut_short_is_refused() {
    let mut cut = b"IKCFG_ST".to_vec();
    cut.extend_from_slice(&gzip(SMALL.as_bytes()));
    assert!(refused(&cut).contains("cut short"));
    // The end mark is there, and the gzip stream stops before its end.
    let gz = gzip(SMALL.as_bytes());
    assert!(refused(&marked(&gz[..gz.len() - 12])).contains("does not decode"));
}

#[test]
fn a_blob_that_is_not_gzip_is_refused() {
    assert!(refused(&marked(b"CONFIG_X=y\n")).contains("not gzip"));
}

#[test]
fn a_bad_bzimage_is_refused() {
    let good = bzimage(&gzip(&marked(&gzip(SMALL.as_bytes()))));
    assert!(refused(&good[..good.len() - 40]).contains("outside the file"));
    let mut old = good.clone();
    old[0x206..0x208].copy_from_slice(&0x0206u16.to_le_bytes());
    assert!(refused(&old).contains("2.08"));
    for (magic, word) in [(&[0x5d, 0, 0][..], "lzma"), (&[0x04, 0x22, 0x4d, 0x18], "lz4"), (b"BZh9", "bzip2")] {
        assert!(refused(&bzimage(magic)).contains(word), "{word}");
    }
}

#[test]
fn a_payload_that_stops_before_the_blob_is_refused() {
    let gz = gzip(&marked(&gzip(SMALL.as_bytes())));
    let mut payload = gz[..gz.len() / 2].to_vec();
    payload.push(0);
    assert!(refused(&bzimage(&payload)).contains("does not decode"));
}

#[test]
fn a_config_alone_gives_builtin_and_the_module_symbols() {
    let tree = Tree::from_config(SMALL);
    assert_eq!(tree.have("9p"), Have::Builtin);
    assert_eq!(tree.have("virtiofs"), Have::Missing);
    assert_eq!(tree.have("erofs"), Have::Missing);
    assert_eq!(tree.config("EROFS_FS"), Some("m"));
    assert_eq!(tree.config("VIRTIO_FS"), Some("n"));
    let c = tree.closure(&[Want::need("erofs", "the image")]).unwrap();
    assert_eq!(c.missing[0].to_string(), "erofs (CONFIG_EROFS_FS=m) for the image");
}

#[test]
fn a_file_of_a_kernel_is_read_by_its_path() {
    let dir = std::env::temp_dir().join(format!("pod-guest-ikconfig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bzImage");
    std::fs::write(&path, bzimage(&gzip(&marked(&gzip(SMALL.as_bytes()))))).unwrap();
    assert_eq!(kernel_config_file(&path).unwrap().as_deref(), Some(SMALL));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The real kernel of a podos release: `POD_GUEST_KERNEL` names a file
/// (`native-x86_64-bzImage` or `native-arm64-Image`) that the test reads as
/// data. It does not run it.
#[test]
#[ignore = "needs POD_GUEST_KERNEL, a native kernel of a podos release"]
fn a_native_kernel_of_podos_gives_its_config() {
    let path = std::env::var("POD_GUEST_KERNEL").expect("POD_GUEST_KERNEL");
    let text = kernel_config_file(std::path::Path::new(&path)).unwrap().expect("IKCONFIG");
    let tree = Tree::from_config(&text);
    for (name, have) in tree.guest_drivers() {
        assert_eq!(have, Have::Builtin, "{name}");
    }
    assert_eq!(tree.config("MODULES"), Some("y"));
}
