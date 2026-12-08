//! The sums of a manifest (PodUtils/podvm#744).

#![cfg(target_os = "linux")]

use pod_oci::spec::Manifest;

fn manifest(config: (&str, u64), layers: &[(&str, u64)]) -> Manifest {
    let blob = |(digest, size): (&str, u64)| format!(r#"{{"digest":"sha256:{digest:0>64}","size":{size}}}"#);
    let layers: Vec<String> = layers.iter().map(|l| blob(*l)).collect();
    let text = format!(r#"{{"schemaVersion":2,"config":{},"layers":[{}]}}"#, blob(config), layers.join(","));
    serde_json::from_str(&text).expect("a manifest")
}

/// The store keeps one blob for each digest, so a layer that the manifest
/// names two times counts once, as docker counts it.
#[test]
fn stored_bytes_counts_each_blob_once_by_its_digest() {
    let twice = manifest(("c", 100), &[("a", 1000), ("b", 32), ("b", 32)]);
    assert_eq!(twice.stored_bytes(), 1132);
    let distinct = manifest(("c", 100), &[("a", 1000), ("b", 32), ("d", 32)]);
    assert_eq!(distinct.stored_bytes(), 1164);
    assert_eq!(manifest(("c", 7), &[]).stored_bytes(), 7);
}
