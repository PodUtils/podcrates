//! Append one layer of static files to an OCI image in a layout directory,
//! with no daemon and the same bytes on each run. The layer is a tar with
//! owner 0:0, mtime 0 and sorted paths, compressed by `pod-gzip` at a fixed
//! level. The new configuration and the new manifest are written with sorted
//! keys and no new time, so the digest of the image depends only on the base
//! image and the files ([`Appended::key`]).
//!
//! [`unpack_archive`] and [`pack_layout`] move a layout between a tar archive
//! and a directory.

mod archive;
mod tarw;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

pub use archive::{pack_layout, unpack_archive};

use crate::digest::{Digest, Verifier};
use crate::error::{Class, Result, io, registry, usage};
use crate::layout::{OCI_LAYOUT, REF_ANNOTATION};
use crate::spec::{Config, Fetched, MEDIA_DOCKER_MANIFEST, Manifest, check_layers};

/// The media type of the new layer in an OCI manifest.
pub const MEDIA_LAYER_GZIP: &str = "application/vnd.oci.image.layer.v1.tar+gzip";
/// The media type of the new layer in a docker manifest.
pub const MEDIA_DOCKER_LAYER_GZIP: &str = "application/vnd.docker.image.rootfs.diff.tar.gzip";
/// The level of `pod-gzip` for the layer.
pub const LEVEL: u32 = 6;
/// The most bytes of `index.json`, a manifest or a configuration.
const DOCUMENT_CEILING: u64 = 4 << 20;
/// The mode bits that a member may have.
const MODE_MASK: u32 = 0o7777;
/// The mode of a directory that a path implies.
const IMPLIED_DIR_MODE: u32 = 0o755;
/// The longest path of a member.
const PATH_MAX: usize = 4096;

/// What a member of the layer holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// A regular file with its bytes.
    Data(Vec<u8>),
    /// A directory.
    Dir,
    /// A symbolic link with its target.
    Symlink(String),
}

/// One member of the layer. `path` is relative to the root of the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    /// The permission bits, at most `0o7777`.
    pub mode: u32,
    pub body: Body,
}

impl File {
    pub fn data(path: &str, mode: u32, bytes: &[u8]) -> File {
        File { path: path.into(), mode, body: Body::Data(bytes.to_vec()) }
    }

    pub fn dir(path: &str, mode: u32) -> File {
        File { path: path.into(), mode, body: Body::Dir }
    }

    pub fn symlink(path: &str, target: &str) -> File {
        File { path: path.into(), mode: 0o777, body: Body::Symlink(target.into()) }
    }
}

/// The settings of [`append_layer`].
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The manifest of the base image, when `index.json` names more than
    /// one. A multi-platform index needs it, and it names a manifest, not
    /// an index.
    pub manifest: Option<Digest>,
    /// The name of the new image (`REF_ANNOTATION`). Default: the name of
    /// the base image, when it has one.
    pub refname: Option<String>,
}

/// A layer: the gzip bytes and the two digests.
#[derive(Debug, Clone)]
pub struct Layer {
    pub gzip: Vec<u8>,
    /// The digest of the gzip bytes: the digest in the manifest.
    pub digest: Digest,
    /// The digest of the tar: the `diff_id` in the configuration.
    pub diff_id: Digest,
}

/// What [`append_layer`] wrote.
#[derive(Debug, Clone)]
pub struct Appended {
    pub manifest: Digest,
    pub config: Digest,
    pub layer: Digest,
    pub diff_id: Digest,
    /// [`overlay_digest`] of the files.
    pub overlay: Digest,
    /// The digest of the base manifest, then the overlay digest.
    pub key: Digest,
}

enum Kind<'a> {
    Data(&'a [u8]),
    Dir,
    Link(&'a str),
}

fn check_path(path: &str) -> Result<()> {
    let bad = |why: &str| usage(format!("the layer path {path:?} {why}"));
    if path.is_empty() || path.len() > PATH_MAX {
        return Err(bad("is empty or longer than 4096 bytes"));
    }
    if path.starts_with('/') {
        return Err(bad("is absolute"));
    }
    if path.contains('\0') {
        return Err(bad("holds a NUL byte"));
    }
    for part in path.split('/') {
        match part {
            ".." => return Err(bad("holds a `..` component")),
            "." => return Err(bad("holds a `.` component")),
            "" => return Err(bad("holds an empty component")),
            _ => {}
        }
    }
    Ok(())
}

/// The members of the layer in order: the files, and a directory for each
/// parent that no file names. The order is the byte order of the paths.
fn plan(files: &[File]) -> Result<BTreeMap<String, (u32, Kind<'_>)>> {
    let mut map: BTreeMap<String, (u32, Kind<'_>)> = BTreeMap::new();
    for f in files {
        check_path(&f.path)?;
        if f.mode > MODE_MASK {
            return Err(usage(format!("{}: the mode {:o} has bits past 0o7777", f.path, f.mode)));
        }
        let kind = match &f.body {
            Body::Data(d) => Kind::Data(d),
            Body::Dir => Kind::Dir,
            Body::Symlink(t) if t.is_empty() || t.contains('\0') => {
                return Err(usage(format!("{}: the link target is empty or holds a NUL byte", f.path)));
            }
            Body::Symlink(t) => Kind::Link(t),
        };
        if map.insert(f.path.clone(), (f.mode, kind)).is_some() {
            return Err(usage(format!("the layer names {:?} two times", f.path)));
        }
    }
    let paths: Vec<String> = map.keys().cloned().collect();
    for path in paths {
        for (at, _) in path.match_indices('/') {
            let parent = &path[..at];
            match map.get(parent) {
                None => {
                    map.insert(parent.to_string(), (IMPLIED_DIR_MODE, Kind::Dir));
                }
                Some((_, Kind::Dir)) => {}
                Some(_) => return Err(usage(format!("{parent:?} is not a directory and {path:?} is under it"))),
            }
        }
    }
    Ok(map)
}

/// The digest of the list of files: each member in order with its path,
/// kind, mode and the digest of its content. Two lists with the same
/// members have the same digest, in any input order.
pub fn overlay_digest(files: &[File]) -> Result<Digest> {
    let mut text = Vec::new();
    for (path, (mode, kind)) in plan(files)? {
        let (tag, body) = match kind {
            Kind::Data(d) => ("file", Digest::of(d).to_string()),
            Kind::Dir => ("dir", String::new()),
            Kind::Link(t) => ("link", t.to_string()),
        };
        text.extend(format!("{path}\0{tag}\0{mode:o}\0{body}\n").into_bytes());
    }
    Ok(Digest::of(&text))
}

/// Build the layer of `files`.
pub fn build_layer(files: &[File]) -> Result<Layer> {
    let mut tar = Vec::new();
    for (path, (mode, kind)) in plan(files)? {
        let (flag, link, data): (u8, &str, &[u8]) = match kind {
            Kind::Data(d) => (b'0', "", d),
            Kind::Dir => (b'5', "", b""),
            Kind::Link(t) => (b'2', t, b""),
        };
        tarw::write(&mut tar, &tarw::Member { path: &path, mode, flag, link, data })?;
    }
    tarw::finish(&mut tar);
    let diff_id = Digest::of(&tar);
    let mut gz = pod_gzip::Members::with_level(Vec::new(), pod_gzip::host_threads(), LEVEL);
    let gzip = gz.write_all(&tar).and_then(|()| gz.finish()).map_err(|e| io("the layer", e))?;
    Ok(Layer { digest: Digest::of(&gzip), gzip, diff_id })
}

/// The bytes of `value` with the keys of each object sorted, with no
/// space. A feature of `serde_json` that keeps the order of the keys does
/// not change them.
fn canonical(value: &Value) -> Vec<u8> {
    fn walk(v: &Value, out: &mut Vec<u8>) {
        match v {
            Value::Object(m) => {
                let sorted: BTreeMap<&String, &Value> = m.iter().collect();
                out.push(b'{');
                for (i, (k, v)) in sorted.into_iter().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    out.extend(Value::String(k.clone()).to_string().into_bytes());
                    out.push(b':');
                    walk(v, out);
                }
                out.push(b'}');
            }
            Value::Array(a) => {
                out.push(b'[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    walk(v, out);
                }
                out.push(b']');
            }
            other => out.extend(other.to_string().into_bytes()),
        }
    }
    let mut out = Vec::new();
    walk(value, &mut out);
    out
}

fn blob_file(dir: &Path, digest: &Digest) -> PathBuf {
    dir.join(digest.blob_path())
}

/// Read a document of a layout: at most `DOCUMENT_CEILING` bytes, and the
/// digest checked when `want` is given.
fn read_document(path: &Path, want: Option<&Digest>) -> Result<Vec<u8>> {
    let file = fs::File::open(path).map_err(|e| io(path.display(), e))?;
    let mut bytes = Vec::new();
    file.take(DOCUMENT_CEILING + 1).read_to_end(&mut bytes).map_err(|e| io(path.display(), e))?;
    if bytes.len() as u64 > DOCUMENT_CEILING {
        return Err(registry(Class::Policy, format!("{}: a document of more than 4 MiB", path.display())));
    }
    if let Some(want) = want {
        let got = Digest::of(&bytes);
        if got != *want {
            return Err(crate::error::Refusal::Digest {
                what: path.display().to_string(),
                want: want.to_string(),
                got: got.to_string(),
            }
            .failure());
        }
    }
    Ok(bytes)
}

/// Write `bytes` as the blob `digest` of the layout `dir`, through a
/// temporary name.
fn write_blob(dir: &Path, digest: &Digest, bytes: &[u8]) -> Result<()> {
    let path = blob_file(dir, digest);
    write_file(&path, |f| f.write_all(bytes))
}

fn write_file(path: &Path, fill: impl FnOnce(&mut fs::File) -> std::io::Result<()>) -> Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| io(parent.display(), e))?;
    let tmp = path.with_extension("part");
    let result = fs::File::create(&tmp).and_then(|mut f| fill(&mut f).and_then(|()| f.sync_all()));
    result.and_then(|()| fs::rename(&tmp, path)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io(path.display(), e)
    })
}

/// Copy the blob `want` from layout `from` to layout `to`, and check its
/// digest and size while it is copied.
fn copy_blob(from: &Path, to: &Path, want: &Digest, size: u64) -> Result<()> {
    let src = blob_file(from, want);
    let mut file = fs::File::open(&src).map_err(|e| io(src.display(), e))?;
    write_file(&blob_file(to, want), |out| {
        let mut sink = Verifier::new(out);
        std::io::copy(&mut file, &mut sink)?;
        sink.finish(&want.to_string(), want, Some(size)).map(|_| ()).map_err(std::io::Error::other)
    })
}

fn object<'a>(v: &'a mut Value, what: &str) -> Result<&'a mut serde_json::Map<String, Value>> {
    v.as_object_mut().ok_or_else(|| registry(Class::Protocol, format!("the {what} is not a JSON object")))
}

fn parse_value(bytes: &[u8], what: &str) -> Result<Value> {
    serde_json::from_slice(bytes).map_err(|e| registry(Class::Protocol, format!("the {what} does not parse: {e}")))
}

fn descriptor(media_type: &str, digest: &Digest, size: u64) -> Value {
    serde_json::json!({ "mediaType": media_type, "digest": digest.to_string(), "size": size })
}

/// The manifest that `index.json` of `base` names, with its descriptor.
fn select(index: &Value, options: &Options) -> Result<Value> {
    let entries = index.get("manifests").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let mut chosen = entries.iter().filter(|e| match &options.manifest {
        Some(d) => e.get("digest").and_then(Value::as_str) == Some(&d.to_string()),
        None => true,
    });
    match (chosen.next(), chosen.next()) {
        (Some(one), None) => Ok(one.clone()),
        (None, _) => Err(registry(Class::NotFound, "index.json names no such manifest")),
        (Some(_), Some(_)) => {
            Err(registry(Class::Usage, "index.json names more than one manifest: give the digest of one"))
        }
    }
}

/// Append the layer of `files` to the image in the layout directory `base`
/// and write the new image as a layout in `out`. `out` may be `base`: the
/// new blobs are added and `index.json` names the new manifest. The base
/// blobs are checked against their digests and sizes.
pub fn append_layer(base: &Path, out: &Path, files: &[File], options: &Options) -> Result<Appended> {
    let overlay = overlay_digest(files)?;
    let index = parse_value(&read_document(&base.join("index.json"), None)?, "index.json")?;
    let entry = select(&index, options)?;
    let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let base_manifest = Digest::parse(&str_of(&entry, "digest"))?;
    let manifest_bytes = read_document(&blob_file(base, &base_manifest), Some(&base_manifest))?;
    let Fetched::Manifest(typed) = Fetched::parse(&manifest_bytes, Some(&str_of(&entry, "mediaType")))? else {
        return Err(registry(Class::Unsupported, "the base entry is an index: give the digest of a manifest"));
    };
    let config_digest = typed.config.parsed_digest()?;
    let config_bytes = read_document(&blob_file(base, &config_digest), Some(&config_digest))?;
    let typed_config: Config = serde_json::from_slice(&config_bytes)
        .map_err(|e| registry(Class::Protocol, format!("the configuration does not parse: {e}")))?;
    check_layers(&typed, &typed_config)?;
    if typed_config.rootfs.is_none() {
        return Err(registry(Class::Protocol, "the configuration has no rootfs: no diff_id to add"));
    }

    let layer = build_layer(files)?;
    let key = Digest::of(format!("{base_manifest}\n{overlay}\n").as_bytes());

    let mut config = parse_value(&config_bytes, "configuration")?;
    let top = object(&mut config, "configuration")?;
    let diff_ids = top.get_mut("rootfs").and_then(|r| r.get_mut("diff_ids")).and_then(Value::as_array_mut);
    diff_ids
        .ok_or_else(|| registry(Class::Protocol, "the configuration has no diff_ids"))?
        .push(Value::String(layer.diff_id.to_string()));
    if let Some(history) = top.get_mut("history").and_then(Value::as_array_mut) {
        history.push(serde_json::json!({ "created_by": format!("pod-oci append {key}") }));
    }
    let config_out = canonical(&config);
    let config_new = Digest::of(&config_out);

    let media = match typed.media_type.as_str() {
        "" => str_of(&entry, "mediaType"),
        m => m.to_string(),
    };
    let docker = media == MEDIA_DOCKER_MANIFEST;
    let layer_media = if docker { MEDIA_DOCKER_LAYER_GZIP } else { MEDIA_LAYER_GZIP };
    let mut manifest = parse_value(&manifest_bytes, "manifest")?;
    let top = object(&mut manifest, "manifest")?;
    let mut cfg_value = top.get("config").cloned().unwrap_or(Value::Null);
    if let Some(m) = cfg_value.as_object_mut() {
        m.insert("digest".into(), config_new.to_string().into());
        m.insert("size".into(), (config_out.len() as u64).into());
    }
    top.insert("config".into(), cfg_value);
    top.entry("layers").or_insert_with(|| Value::Array(Vec::new()));
    if let Some(layers) = top.get_mut("layers").and_then(Value::as_array_mut) {
        layers.push(descriptor(layer_media, &layer.digest, layer.gzip.len() as u64));
    }
    let manifest_out = canonical(&manifest);
    let manifest_new = Digest::of(&manifest_out);

    // The new documents must pass the same check as the base.
    let new_typed: Manifest = serde_json::from_slice(&manifest_out).map_err(|e| usage(e.to_string()))?;
    let new_config: Config = serde_json::from_slice(&config_out).map_err(|e| usage(e.to_string()))?;
    check_layers(&new_typed, &new_config)?;

    let same = fs::canonicalize(base).ok().is_some_and(|b| fs::canonicalize(out).ok() == Some(b));
    if !same {
        for l in &typed.layers {
            copy_blob(base, out, &l.parsed_digest()?, l.size)?;
        }
    }
    write_blob(out, &layer.digest, &layer.gzip)?;
    write_blob(out, &config_new, &config_out)?;
    write_blob(out, &manifest_new, &manifest_out)?;

    let mut annotations = serde_json::Map::new();
    if let Some(a) = entry.get("annotations").and_then(Value::as_object) {
        annotations = a.clone();
    }
    if let Some(name) = &options.refname {
        annotations.insert(REF_ANNOTATION.into(), name.clone().into());
    }
    let mut desc = descriptor(&media, &manifest_new, manifest_out.len() as u64);
    if !annotations.is_empty() {
        object(&mut desc, "descriptor")?.insert("annotations".into(), Value::Object(annotations));
    }
    let new_index = serde_json::json!({
        "schemaVersion": 2,
        "mediaType": crate::spec::MEDIA_OCI_INDEX,
        "manifests": [desc],
    });
    write_file(&out.join("oci-layout"), |f| f.write_all(OCI_LAYOUT.as_bytes()))?;
    write_file(&out.join("index.json"), |f| f.write_all(&canonical(&new_index)))?;
    Ok(Appended {
        manifest: manifest_new,
        config: config_new,
        layer: layer.digest,
        diff_id: layer.diff_id,
        overlay,
        key,
    })
}
