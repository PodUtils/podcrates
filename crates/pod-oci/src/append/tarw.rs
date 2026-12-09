//! A tar writer with fixed fields: ustar headers, owner 0:0, mtime 0, no
//! user or group name. A name or a link target that does not fit a header
//! goes into a PAX record. The same members give the same bytes.

use crate::error::{Result, usage};

/// The size of a tar block.
const BLOCK: usize = 512;
/// The largest size that the 11 octal digits of a header hold.
pub(super) const MAX_SIZE: u64 = 0o77_777_777_777;

/// One member of a tar.
pub(super) struct Member<'a> {
    pub path: &'a str,
    pub mode: u32,
    /// The type flag: `0` file, `2` symbolic link, `5` directory.
    pub flag: u8,
    pub link: &'a str,
    pub data: &'a [u8],
}

fn octal(field: &mut [u8], value: u64) {
    let width = field.len() - 1;
    let text = format!("{value:0width$o}");
    field[..width].copy_from_slice(text.as_bytes());
}

fn put(field: &mut [u8], text: &[u8]) {
    let n = text.len().min(field.len());
    field[..n].copy_from_slice(&text[..n]);
}

fn header(name: &[u8], mode: u32, size: u64, flag: u8, link: &[u8]) -> [u8; BLOCK] {
    let mut h = [0u8; BLOCK];
    put(&mut h[0..100], name);
    octal(&mut h[100..108], u64::from(mode));
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], size);
    octal(&mut h[136..148], 0);
    h[156] = flag;
    put(&mut h[157..257], link);
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    // The checksum counts its own field as eight spaces.
    h[148..156].fill(b' ');
    let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
    let text = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(text.as_bytes());
    h
}

/// One PAX record: `LEN KEY=VALUE\n`, where LEN counts its own digits.
fn record(key: &str, value: &[u8]) -> Vec<u8> {
    let rest = key.len() + value.len() + 3;
    let mut len = rest + 1;
    while rest + len.to_string().len() != len {
        len = rest + len.to_string().len();
    }
    let mut out = format!("{len} {key}=").into_bytes();
    out.extend_from_slice(value);
    out.push(b'\n');
    out
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(BLOCK), 0);
}

/// The PAX member, when the name or the link needs one, and the header of
/// `m` for a body of `size` bytes.
pub(super) fn head(m: &Member<'_>, size: u64) -> Result<Vec<u8>> {
    if size > MAX_SIZE {
        return Err(usage(format!("{}: a file of more than 8 GiB does not fit a layer", m.path)));
    }
    let mut name = m.path.to_string();
    if m.flag == b'5' {
        name.push('/');
    }
    let mut pax = Vec::new();
    if name.len() > 100 {
        pax.extend(record("path", name.as_bytes()));
    }
    if m.link.len() > 100 {
        pax.extend(record("linkpath", m.link.as_bytes()));
    }
    let mut out = Vec::new();
    if !pax.is_empty() {
        out.extend_from_slice(&header(b"PaxHeaders", 0o644, pax.len() as u64, b'x', b""));
        out.extend_from_slice(&pax);
        pad(&mut out);
    }
    let size = if m.flag == b'0' { size } else { 0 };
    out.extend_from_slice(&header(name.as_bytes(), m.mode, size, m.flag, m.link.as_bytes()));
    Ok(out)
}

/// The zero bytes that end a body of `size` bytes.
pub(super) fn padding(size: u64) -> usize {
    (size as usize).next_multiple_of(BLOCK) - size as usize
}

/// Append `m` to `out`.
pub(super) fn write(out: &mut Vec<u8>, m: &Member<'_>) -> Result<()> {
    out.extend(head(m, m.data.len() as u64)?);
    if m.flag == b'0' {
        out.extend_from_slice(m.data);
        pad(out);
    }
    Ok(())
}

/// The end of a tar: two blocks of zero.
pub(super) fn finish(out: &mut Vec<u8>) {
    out.resize(out.len() + 2 * BLOCK, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    type Row = (String, u32, u8, Vec<u8>, Option<String>);

    fn read_all(bytes: &[u8]) -> Vec<Row> {
        let mut ar = tar::Archive::new(bytes);
        let mut v = Vec::new();
        for e in ar.entries().unwrap() {
            let mut e = e.unwrap();
            let path = e.path().unwrap().to_string_lossy().into_owned();
            let link = e.link_name().unwrap().map(|l| l.to_string_lossy().into_owned());
            let (mode, flag) = (e.header().mode().unwrap(), e.header().entry_type().as_byte());
            let mut data = Vec::new();
            e.read_to_end(&mut data).unwrap();
            v.push((path, mode, flag, data, link));
        }
        v
    }

    #[test]
    fn append_a_short_and_a_long_name_read_back_with_the_fixed_fields() {
        let long = format!("{}/f", "d".repeat(150));
        let target = "t".repeat(130);
        let mut out = Vec::new();
        write(&mut out, &Member { path: "usr", mode: 0o755, flag: b'5', link: "", data: b"" }).unwrap();
        write(&mut out, &Member { path: "usr/a", mode: 0o755, flag: b'0', link: "", data: b"hello" }).unwrap();
        write(&mut out, &Member { path: &long, mode: 0o600, flag: b'0', link: "", data: b"x" }).unwrap();
        write(&mut out, &Member { path: "l", mode: 0o777, flag: b'2', link: &target, data: b"" }).unwrap();
        finish(&mut out);
        assert_eq!(out.len() % BLOCK, 0);
        let got = read_all(&out);
        assert_eq!(got[0], ("usr/".into(), 0o755, b'5', vec![], None));
        assert_eq!(got[1], ("usr/a".into(), 0o755, b'0', b"hello".to_vec(), None));
        assert_eq!(got[2], (long, 0o600, b'0', b"x".to_vec(), None));
        assert_eq!(got[3], ("l".into(), 0o777, b'2', vec![], Some(target)));
        let mut ar = tar::Archive::new(&out[..]);
        for e in ar.entries().unwrap() {
            let e = e.unwrap();
            let h = e.header();
            assert_eq!((h.uid().unwrap(), h.gid().unwrap(), h.mtime().unwrap()), (0, 0, 0));
        }
    }

    #[test]
    fn append_a_record_counts_its_own_length() {
        for v in ["a", &"b".repeat(86), &"c".repeat(87), &"d".repeat(995)] {
            let r = record("path", v.as_bytes());
            let n: usize = std::str::from_utf8(&r).unwrap().split(' ').next().unwrap().parse().unwrap();
            assert_eq!(n, r.len());
        }
    }
}
