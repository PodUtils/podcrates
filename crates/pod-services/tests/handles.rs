//! The handles of `pod_services::id` are the services of `all()`.

use pod_services::{Service, all, get, id};

#[test]
fn a_handle_is_the_service_of_its_id() {
    let handles: [(&str, &Service); 4] = [
        ("letsencrypt-acme", &id::LETSENCRYPT_ACME),
        ("docker-hub-registry", &id::DOCKER_HUB_REGISTRY),
        ("alpine-netboot", &id::ALPINE_NETBOOT),
        ("alpine-netboot-aarch64", &id::ALPINE_NETBOOT_AARCH64),
    ];
    for (name, handle) in handles {
        let by_name = get(name).expect("the service of the id");
        assert_eq!(handle.id(), name);
        assert!(std::ptr::eq(handle, by_name), "{name}: the handle is the one static of the service");
    }
}

/// `build.rs` writes one handle for each file of `services/`.
#[test]
fn the_set_has_one_service_for_each_file() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/services");
    let files = std::fs::read_dir(dir)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".toml"));
    assert_eq!(all().len(), files.count());
}
