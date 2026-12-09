//! `append_layer`: the same bytes on each run, the layer read back by
//! `pod-extract`, the refusals of a path, and the archive form.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use pod_extract::{Layer, Place, Settings, extract};
use pod_oci::Digest;
use pod_oci::append::{Body, File, Options, append_layer, build_layer, pack_layout, unpack_archive};
use pod_oci::spec::{Config, Manifest, check_layers};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("pod-oci-append-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Scratch(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put_blob(dir: &Path, bytes: &[u8]) -> Digest {
    let d = Digest::of(bytes);
    let p = dir.join(d.blob_path());
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
    d
}

/// A layout of one image with one layer that holds `etc/base`. The config
/// has fields that the crate does not model.
fn base_layout(dir: &Path) -> Digest {
    let layer = build_layer(&[File::data("etc/base", 0o644, b"base\n")]).unwrap();
    let layer_digest = put_blob(dir, &layer.gzip);
    let config = serde_json::json!({
        "architecture": "amd64", "os": "linux",
        "created": "2020-01-01T00:00:00Z",
        "config": { "Cmd": ["/bin/sh"], "Labels": { "k": "v" } },
        "rootfs": { "type": "layers", "diff_ids": [layer.diff_id.to_string()] },
        "history": [{ "created": "2020-01-01T00:00:00Z", "created_by": "base" }],
    });
    let config_bytes = serde_json::to_vec(&config).unwrap();
    let config_digest = put_blob(dir, &config_bytes);
    let manifest = serde_json::json!({
        "schemaVersion": 2,
        "mediaType": "application/vnd.oci.image.manifest.v1+json",
        "config": { "mediaType": "application/vnd.oci.image.config.v1+json",
                    "digest": config_digest.to_string(), "size": config_bytes.len() },
        "layers": [{ "mediaType": "application/vnd.oci.image.layer.v1.tar+gzip",
                     "digest": layer_digest.to_string(), "size": layer.gzip.len() }],
    });
    let bytes = serde_json::to_vec(&manifest).unwrap();
    let md = put_blob(dir, &bytes);
    std::fs::write(dir.join("oci-layout"), pod_oci::layout::OCI_LAYOUT).unwrap();
    let index = pod_oci::layout::index_json(
        "application/vnd.oci.image.manifest.v1+json",
        &md,
        bytes.len(),
        "example.invalid/base:1",
    )
    .unwrap();
    std::fs::write(dir.join("index.json"), index).unwrap();
    md
}

fn files() -> Vec<File> {
    vec![
        File::data("usr/local/bin/podssh", 0o755, b"\x7fELF static"),
        File::data("etc/ssl/certs/ca.pem", 0o644, b"pem"),
        File::symlink("usr/bin/podssh", "../local/bin/podssh"),
        File::data(&format!("{}/long", "n".repeat(120)), 0o600, b"long"),
    ]
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[test]
fn append_twice_gives_the_same_digests_and_bytes() {
    let s = Scratch::new("twice");
    let base = s.0.join("base");
    base_layout(&base);
    let a = append_layer(&base, &s.0.join("a"), &files(), &Options::default()).unwrap();
    let mut reversed = files();
    reversed.reverse();
    let b = append_layer(&base, &s.0.join("b"), &reversed, &Options::default()).unwrap();
    assert_eq!((&a.manifest, &a.config, &a.layer, &a.diff_id), (&b.manifest, &b.config, &b.layer, &b.diff_id));
    assert_eq!(a.key, b.key);
    for name in ["index.json", "oci-layout"] {
        assert_eq!(read(&s.0.join("a").join(name)), read(&s.0.join("b").join(name)));
    }
    for d in [&a.manifest, &a.config, &a.layer] {
        assert_eq!(read(&s.0.join("a").join(d.blob_path())), read(&s.0.join("b").join(d.blob_path())));
    }
}

#[test]
fn append_a_change_of_a_file_changes_the_overlay_and_the_image() {
    let s = Scratch::new("change");
    let base = s.0.join("base");
    base_layout(&base);
    let a = append_layer(&base, &s.0.join("a"), &files(), &Options::default()).unwrap();
    let mut other = files();
    other[1] = File::data("etc/ssl/certs/ca.pem", 0o644, b"pem2");
    let b = append_layer(&base, &s.0.join("b"), &other, &Options::default()).unwrap();
    assert_ne!(a.overlay, b.overlay);
    assert_ne!(a.manifest, b.manifest);
    let mut mode = files();
    mode[0].mode = 0o700;
    assert_ne!(append_layer(&base, &s.0.join("c"), &mode, &Options::default()).unwrap().layer, a.layer);
}

#[test]
fn append_makes_the_layer_the_diff_id_and_the_history() {
    let s = Scratch::new("docs");
    let base = s.0.join("base");
    base_layout(&base);
    let out = s.0.join("out");
    let a =
        append_layer(&base, &out, &files(), &Options { refname: Some("x/y:2".into()), ..Options::default() }).unwrap();
    let manifest: Manifest = serde_json::from_slice(&read(&out.join(a.manifest.blob_path()))).unwrap();
    let config: Config = serde_json::from_slice(&read(&out.join(a.config.blob_path()))).unwrap();
    check_layers(&manifest, &config).unwrap();
    assert_eq!(manifest.layers.len(), 2);
    assert_eq!(manifest.layers[1].digest, a.layer.to_string());
    assert_eq!(config.rootfs.unwrap().diff_ids[1], a.diff_id.to_string());
    let raw: serde_json::Value = serde_json::from_slice(&read(&out.join(a.config.blob_path()))).unwrap();
    assert_eq!(raw["created"], "2020-01-01T00:00:00Z", "no new time");
    assert_eq!(raw["config"]["Labels"]["k"], "v", "a field that the crate does not model stays");
    assert_eq!(raw["history"].as_array().unwrap().len(), 2);
    assert!(raw["history"][1].get("created").is_none());
    // The diff_id is the digest of the tar, and the layer digest the one of the gzip.
    let tar = {
        use std::io::Read;
        let mut t = Vec::new();
        flate2::read::MultiGzDecoder::new(&read(&out.join(a.layer.blob_path()))[..]).read_to_end(&mut t).unwrap();
        t
    };
    assert_eq!(Digest::of(&tar), a.diff_id);
    assert_eq!(Digest::of(&read(&out.join(a.layer.blob_path()))), a.layer);
    let index = String::from_utf8(read(&out.join("index.json"))).unwrap();
    assert!(index.contains(&a.manifest.to_string()) && index.contains("x/y:2"), "{index}");
}

#[test]
fn append_layer_reads_back_by_pod_extract_with_its_files_and_modes() {
    let s = Scratch::new("extract");
    let base = s.0.join("base");
    base_layout(&base);
    let out = s.0.join("out");
    let a = append_layer(&base, &out, &files(), &Options::default()).unwrap();
    let manifest: Manifest = serde_json::from_slice(&read(&out.join(a.manifest.blob_path()))).unwrap();
    let layers: Vec<Layer> = manifest
        .layers
        .iter()
        .map(|l| Layer {
            digest: l.digest.clone(),
            media_type: l.media_type.clone(),
            size: l.size,
            blob: out.join(l.parsed_digest().unwrap().blob_path()),
        })
        .collect();
    let place = Place::under(&s.0.join("tree"));
    extract(&Settings::default(), "append test", &layers, &place).unwrap();
    let root = &place.rootfs;
    assert_eq!(read(&root.join("etc/base")), b"base\n");
    assert_eq!(read(&root.join("usr/local/bin/podssh")), b"\x7fELF static");
    let mode = |p: &str| std::fs::metadata(root.join(p)).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode("usr/local/bin/podssh"), 0o755);
    assert_eq!(mode("etc/ssl/certs/ca.pem"), 0o644);
    assert_eq!(mode(&format!("{}/long", "n".repeat(120))), 0o600);
    assert_eq!(std::fs::read_link(root.join("usr/bin/podssh")).unwrap(), Path::new("../local/bin/podssh"));
    assert_eq!(mode("usr/local"), 0o755, "an implied directory");
}

#[test]
fn append_refuses_a_path_that_leaves_the_root_or_is_not_clean() {
    let s = Scratch::new("paths");
    let base = s.0.join("base");
    base_layout(&base);
    for bad in ["../etc/x", "a/../b", "/etc/x", "a//b", "./a", "a/./b", "a/", "", "a\0b"] {
        let e =
            append_layer(&base, &s.0.join("o"), &[File::data(bad, 0o644, b"x")], &Options::default()).expect_err(bad);
        assert!(e.to_string().contains("layer path"), "{bad}: {e}");
        assert!(build_layer(&[File::data(bad, 0o644, b"x")]).is_err(), "{bad}");
    }
    assert!(!s.0.join("o").exists(), "a refusal writes no image");
    let dup = [File::data("a", 0o644, b""), File::data("a", 0o644, b"")];
    assert!(build_layer(&dup).is_err());
    let parent = [File::data("a", 0o644, b""), File::data("a/b", 0o644, b"")];
    assert!(build_layer(&parent).is_err());
    assert!(build_layer(&[File::data("a", 0o10000, b"")]).is_err());
    assert!(build_layer(&[File::symlink("a", "")]).is_err());
    let ok = [File { path: "d".into(), mode: 0o700, body: Body::Dir }, File::data("d/f", 0o644, b"")];
    assert!(build_layer(&ok).is_ok());
}

#[test]
fn append_refuses_a_base_blob_that_does_not_match_its_digest() {
    let s = Scratch::new("tamper");
    let base = s.0.join("base");
    let manifest = base_layout(&base);
    let m: Manifest = serde_json::from_slice(&read(&base.join(manifest.blob_path()))).unwrap();
    let layer = base.join(m.layers[0].parsed_digest().unwrap().blob_path());
    let mut bytes = read(&layer);
    bytes[10] ^= 1;
    std::fs::write(&layer, bytes).unwrap();
    assert!(append_layer(&base, &s.0.join("o"), &files(), &Options::default()).is_err());
    let cfg = base.join(m.config.parsed_digest().unwrap().blob_path());
    std::fs::write(cfg, b"{}").unwrap();
    assert!(append_layer(&base, &s.0.join("p"), &files(), &Options::default()).is_err());
}

#[test]
fn append_in_place_twice_adds_a_third_layer() {
    let s = Scratch::new("inplace");
    let base = s.0.join("base");
    base_layout(&base);
    let a = append_layer(&base, &base, &files(), &Options::default()).unwrap();
    let b = append_layer(&base, &base, &[File::data("x", 0o644, b"x")], &Options::default()).unwrap();
    assert_ne!(a.manifest, b.manifest);
    let manifest: Manifest = serde_json::from_slice(&read(&base.join(b.manifest.blob_path()))).unwrap();
    assert_eq!(manifest.layers.len(), 3);
}

#[test]
fn append_on_an_archive_gives_the_same_image_as_the_directory() {
    let s = Scratch::new("archive");
    let base = s.0.join("base");
    base_layout(&base);
    let direct = append_layer(&base, &s.0.join("d"), &files(), &Options::default()).unwrap();
    let mut tar1 = Vec::new();
    pack_layout(&base, &mut tar1).unwrap();
    let mut tar2 = Vec::new();
    pack_layout(&base, &mut tar2).unwrap();
    assert_eq!(tar1, tar2, "the archive has the same bytes");
    let unpacked = s.0.join("u");
    unpack_archive(&tar1[..], &unpacked).unwrap();
    let via = append_layer(&unpacked, &s.0.join("v"), &files(), &Options::default()).unwrap();
    assert_eq!(direct.manifest, via.manifest);
    let mut out_tar = Vec::new();
    pack_layout(&s.0.join("v"), &mut out_tar).unwrap();
    let again = s.0.join("w");
    unpack_archive(&out_tar[..], &again).unwrap();
    assert_eq!(read(&again.join("index.json")), read(&s.0.join("d").join("index.json")));
}

#[test]
fn append_refuses_an_archive_with_a_foreign_entry() {
    let s = Scratch::new("foreign");
    for name in ["../escape", "etc/passwd", "blobs/sha256/../../x", "./blobs/sha256/zz"] {
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        h.set_cksum();
        // `append_data` refuses `..`, so the name goes into the raw field.
        let mut raw = h.clone();
        raw.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        raw.set_cksum();
        b.append(&raw, &b"x"[..]).unwrap();
        let bytes = b.into_inner().unwrap();
        let dir = s.0.join("x");
        assert!(unpack_archive(&bytes[..], &dir).is_err(), "{name}");
        assert!(!s.0.join("escape").exists());
    }
}
