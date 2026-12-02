//! The reader of the sidecar: each row back as a [`Meta`], so that a
//! consumer of an extracted tree (a disk of the tree, an export) reads what
//! the image meant with no parser of its own.

use pod_core::{Class, Failure, Stage};
use serde_json::{Map, Value};

use super::Meta;
use crate::xattr::Unset;

/// The rows of the sidecar `text`, one for each path, in the order of the
/// first row of each path. A later row of a path wins: a later layer
/// changed the entry, or the extraction wrote the mode that stayed on a
/// directory ([`super::Sidecar::kept_dir`]). An empty line is skipped.
///
/// A row that does not parse is a failure that names its line: the crate
/// writes each row, so such a row is a defect or a damaged file, and a
/// reader that skips it gives the owner and the mode of the tree to the
/// path.
pub fn read(text: &str) -> Result<Vec<Meta>, Failure> {
    let mut rows: Vec<Meta> = Vec::new();
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let m = row(line).map_err(|why| {
            Failure::new(Stage::Host, Class::Protocol, format!("line {} of the sidecar does not parse: {why}", i + 1))
        })?;
        match at.get(&m.path) {
            Some(&n) => rows[n] = m,
            None => {
                at.insert(m.path.clone(), rows.len());
                rows.push(m);
            }
        }
    }
    Ok(rows)
}

/// One row, as [`Meta::to_json`] writes it.
fn row(line: &str) -> Result<Meta, String> {
    let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let o = v.as_object().ok_or("it is not an object")?;
    let path = text(o, "path")?;
    let applied = o.get("applied").and_then(Value::as_object).ok_or("no object \"applied\"")?;
    let xattrs = match o.get("xattrs") {
        None => Vec::new(),
        Some(list) => {
            let list = list.as_array().ok_or("\"xattrs\" is not an array")?;
            list.iter().map(|x| unset(&path, x)).collect::<Result<_, _>>()?
        }
    };
    Ok(Meta {
        uid: number(o, "uid")?,
        gid: number(o, "gid")?,
        mode: mode(o.get("mode")).ok_or("no octal \"mode\"")?,
        applied_uid: number(applied, "uid")?,
        applied_gid: number(applied, "gid")?,
        reason: o
            .get("reason")
            .map(|r| r.as_str().map(str::to_string).ok_or("\"reason\" is not a string"))
            .transpose()?,
        applied_mode: applied.get("mode").map(|m| mode(Some(m)).ok_or("\"applied.mode\" is not octal")).transpose()?,
        xattrs,
        path,
    })
}

/// One attribute of the row of `path`, as [`Unset::to_json`] writes it.
fn unset(path: &str, x: &Value) -> Result<Unset, String> {
    let o = x.as_object().ok_or("an item of \"xattrs\" is not an object")?;
    let value = match o.get("value") {
        None => None,
        Some(v) => Some(v.as_str().and_then(hex).ok_or("an attribute value is not 0x and hex digits")?),
    };
    Ok(Unset { path: path.to_string(), name: text(o, "name")?, value, reason: text(o, "reason")? })
}

fn text(o: &Map<String, Value>, key: &str) -> Result<String, String> {
    o.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("no string {key:?}"))
}

fn number(o: &Map<String, Value>, key: &str) -> Result<u64, String> {
    o.get(key).and_then(Value::as_u64).ok_or_else(|| format!("no number {key:?}"))
}

/// The mode of a row: four octal digits at most (`0640`), as the writer
/// gives `mode & 0o7777`.
fn mode(v: Option<&Value>) -> Option<u32> {
    let s = v?.as_str()?;
    if s.is_empty() || s.len() > 4 || !s.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    u32::from_str_radix(s, 8).ok()
}

/// The value of `getfattr -e hex`: `0x` and pairs of hex digits.
fn hex(s: &str) -> Option<Vec<u8>> {
    let d = s.strip_prefix("0x")?.as_bytes();
    if d.len() % 2 != 0 {
        return None;
    }
    d.chunks(2).map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(path: &str) -> Meta {
        Meta {
            path: path.into(),
            uid: 0,
            gid: 0,
            mode: 0o755,
            applied_uid: 1000,
            applied_gid: 1000,
            reason: None,
            applied_mode: None,
            xattrs: Vec::new(),
        }
    }

    fn unset(path: &str, name: &str, value: Option<Vec<u8>>, reason: &str) -> Unset {
        Unset { path: path.into(), name: name.into(), value, reason: reason.into() }
    }

    /// Each form that [`Meta::to_json`] writes comes back as the same row.
    #[test]
    fn each_form_of_the_writer_reads_back() {
        let rows = [
            Meta { gid: 42, mode: 0o640, reason: Some("gid 42 unmapped".into()), ..meta("etc/shadow") },
            Meta { mode: 0o555, applied_mode: Some(0o755), ..meta("usr/lib") },
            Meta { mode: 0o4755, ..meta("usr/bin/su") },
            Meta {
                xattrs: vec![
                    unset("usr/bin/ping", "security.capability", Some(vec![1, 0, 0, 2, 0x0a]), "EPERM"),
                    unset("usr/bin/ping", "user.x", None, "a bound"),
                    unset("usr/bin/ping", "user.empty", Some(Vec::new()), "EOPNOTSUPP"),
                ],
                ..meta("usr/bin/ping")
            },
            meta("a \"quoted\" \\ path\twith\u{1}control\u{e9}"),
        ];
        let text: String = rows.iter().map(|m| m.to_json() + "\n").collect();
        let back = read(&text).unwrap();
        assert_eq!(back.len(), rows.len());
        for (a, b) in rows.iter().zip(&back) {
            assert_eq!(a.to_json(), b.to_json());
            assert_eq!(a.xattrs, b.xattrs);
        }
    }

    /// A later row of a path wins, in the place of the first row; an empty
    /// line is skipped.
    #[test]
    fn a_later_row_of_a_path_wins() {
        let first = Meta { gid: 8, mode: 0o2775, ..meta("var/mail") };
        let kept = Meta { applied_mode: Some(0o775), ..first.clone() };
        let text = [first.to_json(), meta("etc").to_json(), String::new(), kept.to_json()].join("\n");
        let back = read(&text).unwrap();
        let paths: Vec<&str> = back.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(paths, ["var/mail", "etc"]);
        assert_eq!(back[0].applied_mode, Some(0o775));
    }

    /// A row that does not parse names its line; no row is skipped.
    #[test]
    fn a_row_that_does_not_parse_names_its_line() {
        let good = meta("etc").to_json();
        let bad = [
            r#"{"path":"etc""#,
            r#"{"path":"etc","uid":0,"gid":0,"mode":"0755"}"#,
            r#"{"path":"etc","uid":0,"gid":0,"mode":"755x","applied":{"uid":0,"gid":0}}"#,
            r#"{"path":"etc","uid":0,"gid":0,"mode":"07777","applied":{"uid":0,"gid":0}}"#,
            r#"{"path":"etc","uid":-1,"gid":0,"mode":"0755","applied":{"uid":0,"gid":0}}"#,
            r#"{"path":"e","uid":0,"gid":0,"mode":"0755","applied":{"uid":0,"gid":0},"xattrs":[{"name":"a","value":"0x1","reason":"r"}]}"#,
            r#"{"path":"e","uid":0,"gid":0,"mode":"0755","applied":{"uid":0,"gid":0},"xattrs":[{"name":"a","value":"01","reason":"r"}]}"#,
            r#"{"path":"e","uid":0,"gid":0,"mode":"0755","applied":{"uid":0,"gid":0},"xattrs":[{"name":"a"}]}"#,
            "[1]",
        ];
        for b in bad {
            let e = read(&format!("{good}\n{b}\n")).unwrap_err();
            assert!(e.text().starts_with("line 2 of the sidecar does not parse: "), "{b}: {}", e.text());
            assert_eq!(e.class, Class::Protocol);
        }
    }

    /// The rows of a real sidecar file read back.
    #[test]
    fn the_file_of_the_writer_reads_back() {
        let path = std::env::temp_dir().join(format!("pod-extract-read-{}", std::process::id()));
        let mut sc = super::super::Sidecar::create(&path).unwrap();
        sc.push(&meta("bin")).unwrap();
        sc.push_dir(&Meta { mode: 0o1777, ..meta("tmp") }).unwrap();
        assert!(sc.kept_dir("tmp", 0o777).unwrap());
        sc.finish().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let back = read(&text).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!((back[1].mode, back[1].applied_mode), (0o1777, Some(0o777)));
    }
}
