//! The qcow2 file of a raw disk (PodUtils/podvm#705 ask 2): a reader of
//! the tests gives the bytes back through the L1 and L2 tables and checks
//! each reference count; `qemu-img check` and `qemu-img compare` read the
//! file where the host has `qemu-img`.

use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use pod_core::Class;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pod-guest-qcow2-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir(&d).unwrap();
    d
}

/// The bytes of the disk in the qcow2 file `q`, read through its L1 and
/// L2 tables; and a check of each reference count.
fn read_qcow2(q: &[u8]) -> Vec<u8> {
    let be64 = |at: usize| u64::from_be_bytes(q[at..at + 8].try_into().unwrap());
    let be32 = |at: usize| u32::from_be_bytes(q[at..at + 4].try_into().unwrap());
    assert_eq!(&q[..4], b"QFI\xfb");
    assert_eq!((be32(4), be32(20), be32(96), be32(100)), (3, 16, 4, 104));
    let size = be64(24);
    let (l1_size, l1_at) = (be32(36) as usize, be64(40) as usize);
    let (rt_at, rt_clusters) = (be64(48) as usize, u64::from(be32(56)));
    assert_eq!(q.len() as u64 % CLUSTER, 0);
    let clusters = q.len() as u64 / CLUSTER;
    // Each cluster of the file has the count 1, and no other has one.
    let mut refs = 0u64;
    for k in 0..(rt_clusters * CLUSTER / 8) as usize {
        let rb = be64(rt_at + k * 8) as usize;
        if rb == 0 {
            continue;
        }
        for c in 0..REFS_PER_BLOCK as usize {
            let n = u64::from(u16::from_be_bytes([q[rb + 2 * c], q[rb + 2 * c + 1]]));
            let host = k as u64 * REFS_PER_BLOCK + c as u64;
            assert_eq!(n, u64::from(host < clusters), "the count of cluster {host}");
            refs += n;
        }
    }
    assert_eq!(refs, clusters);
    let mut out = vec![0u8; size as usize];
    for j in 0..l1_size {
        let l2 = be64(l1_at + j * 8);
        if l2 == 0 {
            continue;
        }
        assert_ne!(l2 & COPIED, 0);
        let l2 = (l2 & !COPIED) as usize;
        for e in 0..L2_ENTRIES as usize {
            let d = be64(l2 + e * 8);
            if d == 0 {
                continue;
            }
            let d = (d & !COPIED) as usize;
            let at = (j as u64 * L2_ENTRIES + e as u64) * CLUSTER;
            let n = (size - at).min(CLUSTER) as usize;
            out[at as usize..at as usize + n].copy_from_slice(&q[d..d + n]);
        }
    }
    out
}

fn qemu_img() -> Option<&'static str> {
    ["/usr/bin/qemu-img", "/usr/local/bin/qemu-img"].into_iter().find(|p| Path::new(p).exists())
}

/// A raw disk with clusters past one L2 table, a short last cluster and
/// holes gives a qcow2 file of its bytes; incusd reads the image with
/// qemu-img, which finds no fault and the bytes of the raw disk.
#[test]
fn the_qcow2_file_gives_back_the_raw_disk() {
    let d = scratch("raw");
    let raw_path = d.join("raw");
    let size = (L2_ENTRIES + 3) * CLUSTER + 4096;
    let raw = File::options().read(true).write(true).create_new(true).open(&raw_path).unwrap();
    raw.set_len(size).unwrap();
    for (at, b) in [(0u64, 1u8), (3 * CLUSTER + 7, 2), (size - 1, 3)] {
        raw.write_all_at(&[b], at).unwrap();
    }
    assert_eq!(used_clusters(&raw, size).unwrap(), [0, 3, L2_ENTRIES + 3]);
    let q_path = d.join("q");
    let out = File::create_new(&q_path).unwrap();
    let len = write(&raw, &out).unwrap();
    let q = std::fs::read(&q_path).unwrap();
    assert_eq!(q.len() as u64, len);
    assert_eq!(read_qcow2(&q), std::fs::read(&raw_path).unwrap());
    if let Some(qi) = qemu_img() {
        let ok = |args: &[&str]| {
            let o = std::process::Command::new(qi).args(args).output().unwrap();
            assert!(o.status.success(), "{args:?}: {o:?}");
        };
        let (q, r) = (q_path.to_str().unwrap(), raw_path.to_str().unwrap());
        ok(&["check", "-f", "qcow2", q]);
        ok(&["compare", "-f", "qcow2", "-F", "raw", q, r]);
    } else {
        eprintln!("SKIP: no qemu-img on this host; the reader of the test checked the file");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// A raw disk of zeros gives the header and the tables alone, and a raw
/// disk that is not a whole count of sectors is refused.
#[test]
fn a_disk_of_zeros_has_no_data_cluster_and_a_bad_size_is_refused() {
    let d = scratch("zeros");
    let raw_path = d.join("raw");
    let raw = File::options().read(true).write(true).create_new(true).open(&raw_path).unwrap();
    raw.set_len(64 << 20).unwrap();
    let q_path = d.join("q");
    let len = write(&raw, &File::create_new(&q_path).unwrap()).unwrap();
    let l = Layout::of(64 << 20, Vec::new());
    assert!(l.data.is_empty() && l.l2.is_empty());
    assert_eq!(len, l.total() * CLUSTER);
    assert_eq!(read_qcow2(&std::fs::read(&q_path).unwrap()), vec![0u8; 64 << 20]);
    for bad in [0u64, 513] {
        raw.set_len(bad).unwrap();
        let e = write(&raw, &File::create_new(d.join(format!("q{bad}"))).unwrap()).unwrap_err();
        assert_eq!(e.class, Class::Usage, "{e}");
        assert!(e.to_string().contains(&format!("{bad} bytes")), "{e}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// The layout of each shape: the tables of the L2 entries, and the
/// reference counts that count themselves past one block.
#[test]
fn the_layout_counts_each_cluster_of_the_file() {
    let l = Layout::of((L2_ENTRIES + 3) * CLUSTER + 4096, vec![0, 3, L2_ENTRIES + 3]);
    assert_eq!((l.l1_entries, l.l2.len(), l.data.len()), (2, 2, 3));
    assert_eq!(l.total(), 1 + l.l1_clusters + l.rt_clusters + l.rb_clusters + 2 + 3);
    // More data clusters than one block of counts holds.
    let n = REFS_PER_BLOCK + 10;
    let l = Layout::of(n * CLUSTER, (0..n).collect());
    assert!(l.rb_clusters * REFS_PER_BLOCK >= l.total(), "{} blocks of counts", l.rb_clusters);
    assert!((l.rb_clusters - 1) * REFS_PER_BLOCK < l.total(), "one block too many");
    assert!(l.rt_clusters * CLUSTER / 8 >= l.rb_clusters);
}

/// A disk of parts (bytes before and after the first bytes of a file, as
/// a GPT around its file system) gives a qcow2 file of these bytes and
/// zeros elsewhere; a part that is not on a cluster, that shares a cluster
/// with the part before it, or that ends past the disk is refused.
#[test]
fn a_disk_of_parts_gives_back_each_part_and_zeros_elsewhere() {
    let d = scratch("parts");
    let fs_path = d.join("fs");
    let fs = File::options().read(true).write(true).create_new(true).open(&fs_path).unwrap();
    // The file is longer than its part: the bytes past the part stay out.
    let fs_bytes = 3 * CLUSTER + 1536;
    fs.set_len(fs_bytes + CLUSTER).unwrap();
    for (at, b) in [(0u64, 0x11u8), (fs_bytes / 2, 0x22), (fs_bytes - 1, 0x33), (fs_bytes + 7, 0x44)] {
        fs.write_all_at(&[b], at).unwrap();
    }
    let size = 8 * CLUSTER;
    let head = vec![0xaa; 1024];
    let tail = vec![0xbb; CLUSTER as usize];
    let disk = Disk::new(
        size,
        vec![
            Part::Bytes(0, head.clone()),
            Part::File(CLUSTER, &fs, fs_bytes),
            Part::Bytes(size - CLUSTER, tail.clone()),
        ],
    )
    .unwrap();
    assert_eq!(disk.size(), size);
    assert_eq!(disk.used_clusters().unwrap(), [0, 1, 2, 4, 7]);
    let q_path = d.join("q");
    let len = write_disk(&disk, &File::create_new(&q_path).unwrap()).unwrap();
    let q = std::fs::read(&q_path).unwrap();
    assert_eq!(q.len() as u64, len);
    let mut want = vec![0u8; size as usize];
    want[..head.len()].copy_from_slice(&head);
    let fs_all = std::fs::read(&fs_path).unwrap();
    want[CLUSTER as usize..(CLUSTER + fs_bytes) as usize].copy_from_slice(&fs_all[..fs_bytes as usize]);
    want[(size - CLUSTER) as usize..].copy_from_slice(&tail);
    assert_eq!(read_qcow2(&q), want);
    let refused = |parts: Vec<Part>, size: u64| {
        let e = Disk::new(size, parts).unwrap_err();
        assert_eq!(e.class, Class::Usage, "{e}");
        e.to_string()
    };
    let e = refused(vec![Part::Bytes(0, vec![1; 10]), Part::File(CLUSTER / 2, &fs, fs_bytes)], size);
    assert!(e.contains("does not fit its clusters"), "{e}");
    let e = refused(vec![Part::Bytes(0, vec![1; CLUSTER as usize + 1]), Part::Bytes(CLUSTER, vec![1])], size);
    assert!(e.contains(&format!("at {CLUSTER} ")), "the part that shares a cluster: {e}");
    let e = refused(vec![Part::Bytes(size - CLUSTER, vec![1; CLUSTER as usize + 1])], size);
    assert!(e.contains("does not fit"), "{e}");
    assert!(refused(vec![Part::Bytes(u64::MAX - 1, vec![1; 2])], size).contains("does not fit"));
    for bad in [0u64, 513] {
        assert!(refused(Vec::new(), bad).contains(&format!("{bad} bytes")));
    }
    std::fs::remove_dir_all(&d).unwrap();
}
