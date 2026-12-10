//! The pin of `rungvx` of PodUtils/static-pkgs (PodUtils/podvm#829): each
//! asset of the release for an x86_64 and an aarch64 host, with its SHA-256
//! and length from the signed `SHA256SUMS`.

use pod_services::Service;

const RELEASE: &str = "gvx-0.37.10002026120700";

fn service() -> &'static Service {
    pod_services::get("static-pkgs-gvx").expect("no service static-pkgs-gvx")
}

fn is_sha256(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The endpoint, the asset, the SHA-256 and the length of each pin.
const PINS: [(&str, &str, &str, i64); 4] = [
    (
        "rungvx-x86-64",
        "rungvx-x86_64-Linux-full",
        "347917227607cbdbb7e472e9cbe76279bbb19c36b67edb231405f83182db1983",
        44_649_256,
    ),
    (
        "rungvx-aarch64",
        "rungvx-aarch64-Linux-full",
        "ead7880f44e2321ce0306b93190bd16320d3368c5fb20bd8a7b6e15df644570f",
        41_198_824,
    ),
    (
        "gvx-amd64",
        "gvx-0.37.10002026120700-linux-amd64.tar.gz",
        "eb4603deb92ee65b7d0036afe3de311c4d6af6f3122039db400b4aaeea61899c",
        15_326_096,
    ),
    (
        "gvx-arm64",
        "gvx-0.37.10002026120700-linux-arm64.tar.gz",
        "40d8e3495187350118d51303a340fb1fad08fecb79b28a2d853fa61b52f130b5",
        13_794_825,
    ),
];

/// Each endpoint is one asset of the release, with a watch that follows it.
#[test]
fn rungvx_is_pinned_for_each_host_by_sha256_and_length() {
    let s = service();
    assert_eq!(s.party(), "PodUtils");
    assert_eq!(s.text("version"), Some("0.37.10002026120700"));
    assert_eq!(s.text("release"), Some(RELEASE));
    assert_eq!(s.endpoints().len(), PINS.len());
    for (name, file, sha, bytes) in PINS {
        let path = format!("/PodUtils/static-pkgs/releases/download/{RELEASE}/{file}");
        let endpoint = s.endpoint(name).unwrap();
        assert_eq!((endpoint.host(), endpoint.path()), ("github.com", Some(path.as_str())), "{name}");
        assert_eq!(s.text(&format!("{name}-sha256")), Some(sha), "{name}");
        assert!(is_sha256(sha), "{name}");
        assert_eq!(s.int(&format!("{name}-bytes")), Some(bytes), "{name}");
        let watched = s.watches().iter().any(|w| w.arg("endpoint").and_then(|v| v.as_text()) == Some(name));
        assert!(watched, "{name} has no watch");
    }
}

/// The archive of a host holds `./bin/rungvx`: the bytes of the bare asset.
#[test]
fn the_archive_of_a_host_holds_the_binary_of_the_bare_asset() {
    let s = service();
    for (archive, bare) in [("gvx-amd64", "rungvx-x86-64"), ("gvx-arm64", "rungvx-aarch64")] {
        assert_eq!(s.text(&format!("{archive}-member")), Some("./bin/rungvx"), "{archive}");
        assert_eq!(s.text(&format!("{archive}-bin-sha256")), s.text(&format!("{bare}-sha256")), "{archive}");
        assert_eq!(s.int(&format!("{archive}-bin-bytes")), s.int(&format!("{bare}-bytes")), "{archive}");
    }
}

/// The five patches of the release are a fact of the pin.
#[test]
fn the_pin_names_the_five_patches() {
    let patches = service().text("patches").expect("the fact patches");
    for n in ["472", "473", "474", "475", "478"] {
        assert!(patches.contains(&format!("gvx-{n}")), "{patches}");
    }
}
