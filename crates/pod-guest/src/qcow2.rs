//! A qcow2 file of a raw disk, with no tool of the host. incusd takes the
//! disk of a VM image as qcow2 only: it reads the image with `qemu-img
//! info -f qcow2` and refuses each other format.
//!
//! The file is qcow2 version 3 with 64 KiB clusters and 16-bit reference
//! counts, in this order: the header, the L1 table, the reference count
//! table, the reference count blocks, the L2 tables and the data clusters.
//! A cluster of the raw disk that has only zeros is not in the file: its
//! L2 entry stays 0, and a reader gets zeros. Each cluster of the file has
//! the reference count 1, and each L1 and L2 entry has the flag COPIED.
//! The holes of a sparse raw disk are passed over with `SEEK_DATA` and
//! `SEEK_HOLE`, where the file system has them.
//!
//! [`write()`] takes a raw disk of one file. [`write_disk`] takes a [`Disk`]
//! of parts: a partition table is bytes before and after the file of its
//! file system (the root disk of an incus VM is a GPT, as incusd moves the
//! second header of the GPT after it grows the volume).

#[cfg(test)]
mod tests;

use std::fs::File;
use std::os::unix::fs::FileExt;

use pod_core::{Class, Failure, Stage};

use crate::{Result, failure};

/// The bits of a cluster: 64 KiB.
pub const CLUSTER_BITS: u32 = 16;
pub const CLUSTER: u64 = 1 << CLUSTER_BITS;
/// The entries of one L2 table.
pub const L2_ENTRIES: u64 = CLUSTER / 8;
/// The 16-bit reference counts of one block.
pub const REFS_PER_BLOCK: u64 = CLUSTER / 2;
/// The flag of an entry whose cluster has the reference count 1.
pub const COPIED: u64 = 1 << 63;
const MAGIC: u32 = 0x5146_49fb;
const HEADER_LEN: u32 = 104;

/// The places of the parts of one file, in clusters of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The size of the disk in bytes.
    pub size: u64,
    pub l1_entries: u64,
    pub l1_clusters: u64,
    pub rt_clusters: u64,
    pub rb_clusters: u64,
    /// The L1 index of each L2 table, in order.
    pub l2: Vec<u64>,
    /// The cluster of the disk of each data cluster, in order.
    pub data: Vec<u64>,
}

impl Layout {
    /// The layout of a disk of `size` bytes whose clusters `data` (sorted,
    /// each once) hold bytes that are not zero.
    pub fn of(size: u64, data: Vec<u64>) -> Layout {
        let clusters = size.div_ceil(CLUSTER);
        let l1_entries = clusters.div_ceil(L2_ENTRIES).max(1);
        let l1_clusters = (l1_entries * 8).div_ceil(CLUSTER);
        let mut l2: Vec<u64> = data.iter().map(|c| c / L2_ENTRIES).collect();
        l2.dedup();
        let base = 1 + l1_clusters + l2.len() as u64 + data.len() as u64;
        // The blocks count themselves and the table: a fixed point.
        let (mut rt, mut rb) = (1u64, 1u64);
        loop {
            let total = base + rt + rb;
            let need_rb = total.div_ceil(REFS_PER_BLOCK);
            let need_rt = (need_rb * 8).div_ceil(CLUSTER);
            if (need_rb, need_rt) == (rb, rt) {
                break;
            }
            (rb, rt) = (need_rb.max(rb), need_rt.max(rt));
        }
        Layout { size, l1_entries, l1_clusters, rt_clusters: rt, rb_clusters: rb, l2, data }
    }

    fn l1_at(&self) -> u64 {
        1
    }
    fn rt_at(&self) -> u64 {
        self.l1_at() + self.l1_clusters
    }
    fn rb_at(&self) -> u64 {
        self.rt_at() + self.rt_clusters
    }
    fn l2_at(&self) -> u64 {
        self.rb_at() + self.rb_clusters
    }
    fn data_at(&self) -> u64 {
        self.l2_at() + self.l2.len() as u64
    }

    /// The clusters of the file.
    pub fn total(&self) -> u64 {
        self.data_at() + self.data.len() as u64
    }

    /// The header of the file (one cluster, zeros past it).
    pub fn header(&self) -> Vec<u8> {
        let mut h = vec![0u8; CLUSTER as usize];
        let mut put = |at: usize, v: &[u8]| h[at..at + v.len()].copy_from_slice(v);
        put(0, &MAGIC.to_be_bytes());
        put(4, &3u32.to_be_bytes());
        put(20, &CLUSTER_BITS.to_be_bytes());
        put(24, &self.size.to_be_bytes());
        put(36, &(self.l1_entries as u32).to_be_bytes());
        put(40, &(self.l1_at() * CLUSTER).to_be_bytes());
        put(48, &(self.rt_at() * CLUSTER).to_be_bytes());
        put(56, &(self.rt_clusters as u32).to_be_bytes());
        put(96, &4u32.to_be_bytes()); // refcount_order: 16 bits
        put(100, &HEADER_LEN.to_be_bytes());
        // At 104: the end of the header extensions (type 0), zeros.
        h
    }

    /// The tables of the file: each (offset in bytes, bytes), in order.
    pub fn tables(&self) -> Vec<(u64, Vec<u8>)> {
        let mut out = Vec::new();
        let mut l1 = vec![0u8; (self.l1_clusters * CLUSTER) as usize];
        for (k, j) in self.l2.iter().enumerate() {
            let at = (j * 8) as usize;
            let v = ((self.l2_at() + k as u64) * CLUSTER) | COPIED;
            l1[at..at + 8].copy_from_slice(&v.to_be_bytes());
        }
        out.push((self.l1_at() * CLUSTER, l1));
        let mut rt = vec![0u8; (self.rt_clusters * CLUSTER) as usize];
        for k in 0..self.rb_clusters {
            let at = (k * 8) as usize;
            rt[at..at + 8].copy_from_slice(&((self.rb_at() + k) * CLUSTER).to_be_bytes());
        }
        out.push((self.rt_at() * CLUSTER, rt));
        let mut rb = vec![0u8; (self.rb_clusters * CLUSTER) as usize];
        for c in 0..self.total() {
            rb[(c * 2) as usize + 1] = 1;
        }
        out.push((self.rb_at() * CLUSTER, rb));
        // `data` is sorted: the clusters of each L2 table come together.
        let mut n = 0usize;
        for (k, j) in self.l2.iter().enumerate() {
            let mut t = vec![0u8; CLUSTER as usize];
            while let Some(c) = self.data.get(n).filter(|c| *c / L2_ENTRIES == *j) {
                let at = ((c % L2_ENTRIES) * 8) as usize;
                let v = ((self.data_at() + n as u64) * CLUSTER) | COPIED;
                t[at..at + 8].copy_from_slice(&v.to_be_bytes());
                n += 1;
            }
            out.push(((self.l2_at() + k as u64) * CLUSTER, t));
        }
        out
    }

    /// The offset in the file of the data cluster `n` of [`Layout::data`].
    pub fn data_offset(&self, n: usize) -> u64 {
        (self.data_at() + n as u64) * CLUSTER
    }
}

/// The extents of `f` that can hold bytes: `SEEK_DATA` and `SEEK_HOLE`
/// where the file system has them, else the whole file.
fn extents(f: &File, size: u64) -> Vec<(u64, u64)> {
    use rustix::fs::{SeekFrom, seek};
    let mut out = Vec::new();
    let mut at = 0u64;
    while at < size {
        let data = match seek(f, SeekFrom::Data(at)) {
            Ok(d) => d,
            // No data past `at`.
            Err(rustix::io::Errno::NXIO) => break,
            // No hole support.
            Err(_) => return vec![(0, size)],
        };
        let hole = match seek(f, SeekFrom::Hole(data)) {
            Ok(h) if h > data => h,
            _ => return vec![(0, size)],
        };
        out.push((data, hole.min(size)));
        at = hole;
    }
    out
}

/// The clusters of the raw disk `f` of `size` bytes that hold a byte that
/// is not zero, sorted.
pub fn used_clusters(f: &File, size: u64) -> std::io::Result<Vec<u64>> {
    Disk { size, parts: vec![Part::File(0, f, size)] }.used_clusters()
}

/// A part of a raw disk: bytes, or the first bytes of a file, at an
/// offset of the disk. A partition table is bytes before and after the
/// file of its file system, so such a disk is never one file.
#[derive(Debug)]
pub enum Part<'a> {
    /// The bytes, at the offset.
    Bytes(u64, Vec<u8>),
    /// The first bytes of the file (the count), at the offset.
    File(u64, &'a File, u64),
}

impl Part<'_> {
    fn at(&self) -> u64 {
        match self {
            Part::Bytes(at, _) | Part::File(at, _, _) => *at,
        }
    }

    fn len(&self) -> u64 {
        match self {
            Part::Bytes(_, b) => b.len() as u64,
            Part::File(_, _, len) => *len,
        }
    }

    /// The first cluster of the disk past the part.
    fn end_cluster(&self) -> u64 {
        (self.at() + self.len()).div_ceil(CLUSTER)
    }

    /// Read the bytes of the part from `off` (an offset in the part).
    fn read_at(&self, buf: &mut [u8], off: u64) -> std::io::Result<()> {
        match self {
            Part::Bytes(_, b) => {
                buf.copy_from_slice(&b[off as usize..off as usize + buf.len()]);
                Ok(())
            }
            Part::File(_, f, _) => f.read_exact_at(buf, off),
        }
    }
}

/// A raw disk of `size` bytes made of parts, with zeros elsewhere.
#[derive(Debug)]
pub struct Disk<'a> {
    size: u64,
    parts: Vec<Part<'a>>,
}

impl<'a> Disk<'a> {
    /// The disk of `parts`, in the order of their offsets. Each part starts
    /// on a cluster and shares no cluster with the part before it, so a
    /// cluster of the disk has the bytes of one part at most. A disk of no
    /// byte or of a size that is not a whole count of sectors of 512
    /// bytes, a part that does not start on a cluster, a part that shares
    /// a cluster with the part before it, and a part that ends past `size`
    /// are each a [`Class::Usage`] failure.
    pub fn new(size: u64, parts: Vec<Part<'a>>) -> Result<Disk<'a>> {
        if size == 0 || !size.is_multiple_of(512) {
            return Err(failure(Class::Usage, format!("the raw disk has {size} bytes, not a whole count of sectors")));
        }
        let mut free = 0u64;
        for p in &parts {
            let fits = p.at().checked_add(p.len()).is_some_and(|end| end <= size);
            if !p.at().is_multiple_of(CLUSTER) || p.at() / CLUSTER < free || !fits {
                return Err(failure(
                    Class::Usage,
                    format!(
                        "a part of {} bytes at {} of a disk of {size} bytes does not fit its clusters",
                        p.len(),
                        p.at()
                    ),
                ));
            }
            free = p.end_cluster();
        }
        Ok(Disk { size, parts })
    }

    /// The bytes of the disk.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The clusters that hold a byte that is not zero, sorted.
    pub fn used_clusters(&self) -> std::io::Result<Vec<u64>> {
        let mut out: Vec<u64> = Vec::new();
        let mut buf = vec![0u8; CLUSTER as usize];
        for p in &self.parts {
            let base = p.at() / CLUSTER;
            let spans = match p {
                Part::Bytes(_, b) => vec![(0, b.len() as u64)],
                Part::File(_, f, len) => extents(f, *len),
            };
            for (start, end) in spans {
                let mut c = start / CLUSTER;
                while c * CLUSTER < end {
                    if out.last() != Some(&(base + c)) {
                        let n = self.read_cluster(base + c, &mut buf)?;
                        if buf[..n].iter().any(|&b| b != 0) {
                            out.push(base + c);
                        }
                    }
                    c += 1;
                }
            }
        }
        Ok(out)
    }

    /// Read the cluster `c` into `buf`; the bytes of the disk in it (the
    /// last cluster can be short).
    fn read_cluster(&self, c: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        let at = c * CLUSTER;
        let n = (self.size - at).min(CLUSTER) as usize;
        buf.fill(0);
        if let Some(p) = self.parts.iter().find(|p| p.at() <= at && c < p.end_cluster()) {
            let off = at - p.at();
            let k = (p.len() - off).min(n as u64) as usize;
            p.read_at(&mut buf[..k], off)?;
        }
        Ok(n)
    }
}

/// Write the qcow2 file of the raw disk `raw` into `out`, a new empty
/// file. The bytes of the file. A raw disk of no byte, or of a size that
/// is not a whole count of sectors of 512 bytes, is a [`Class::Usage`]
/// failure; an I/O error has the class of its kind.
pub fn write(raw: &File, out: &File) -> Result<u64> {
    let size = raw.metadata().map_err(|e| Failure::io(Stage::Host, "write the qcow2 disk", e))?.len();
    write_disk(&Disk::new(size, vec![Part::File(0, raw, size)])?, out)
}

/// Write the qcow2 file of `disk` into `out`, a new empty file. The bytes
/// of the file. An I/O error has the class of its kind.
pub fn write_disk(disk: &Disk, out: &File) -> Result<u64> {
    let io = |e: std::io::Error| Failure::io(Stage::Host, "write the qcow2 disk", e);
    let used = disk.used_clusters().map_err(io)?;
    let l = Layout::of(disk.size, used);
    out.write_all_at(&l.header(), 0).map_err(io)?;
    for (at, bytes) in l.tables() {
        out.write_all_at(&bytes, at).map_err(io)?;
    }
    let mut buf = vec![0u8; CLUSTER as usize];
    for (n, c) in l.data.iter().enumerate() {
        disk.read_cluster(*c, &mut buf).map_err(io)?;
        out.write_all_at(&buf, l.data_offset(n)).map_err(io)?;
    }
    let len = l.total() * CLUSTER;
    out.set_len(len).map_err(io)?;
    Ok(len)
}
