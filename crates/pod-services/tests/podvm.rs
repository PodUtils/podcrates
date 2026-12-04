//! The registries and the guest images of podvm: the constants that podvm
//! compiles in or pins in its experiments (PodUtils/podvm at `0249527`)
//! come back from the files, and each pin has the form of its kind.

use pod_services::Service;

fn service(id: &str) -> &'static Service {
    pod_services::get(id).unwrap_or_else(|| panic!("no service {id}"))
}

fn is_sha256(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The facts of a registry that hold images: one reference or a list.
fn images(registry: &Service) -> Vec<&str> {
    let mut all = Vec::new();
    for fact in registry.facts() {
        if let Some(list) = fact.value().as_texts() {
            all.extend(list.iter().map(|t| t.as_ref()).filter(|t| t.contains("@sha256:")));
        } else if let Some(text) = fact.value().as_text().filter(|t| t.contains("@sha256:")) {
            all.push(text);
        }
    }
    all
}

#[test]
fn each_registry_answers_at_v2_over_https() {
    let ids: Vec<&str> = pod_services::of_kind("oci-registry").map(|s| s.id()).collect();
    assert_eq!(
        ids,
        [
            "docker-hub-registry",
            "ecr-public-registry",
            "gcr-registry",
            "ghcr-registry",
            "mcr-registry",
            "mirror-gcr-registry",
            "opensuse-registry",
            "quay-registry"
        ]
    );
    for id in ids {
        let registry = service(id).endpoint("registry").unwrap_or_else(|| panic!("{id}: no endpoint registry"));
        assert_eq!((registry.scheme(), registry.port(), registry.path()), ("https", 443, Some("/v2/")), "{id}");
        assert!(!images(service(id)).is_empty(), "{id}: no pinned image");
    }
}

#[test]
fn each_pinned_image_is_a_repository_and_a_sha256_digest() {
    for registry in pod_services::of_kind("oci-registry") {
        for image in images(registry) {
            let (name, digest) = image.split_once("@sha256:").unwrap();
            assert!(is_sha256(digest), "{image}");
            let repository = name.split_once(':').map_or(name, |(r, _)| r);
            assert!(!repository.is_empty() && !repository.contains("//"), "{image}");
            assert!(!repository.contains('.'), "{image}: the host is the endpoint, not a part of the name");
        }
    }
}

/// podvm `crates/podvm-image/src/reference.rs` and `crates/podvm/src/images/` (`images.rs` before podvm `0d4b943`).
#[test]
fn the_hub_of_podvm_s_references_is_the_docker_hub_file() {
    let hub = service("docker-hub-registry");
    assert_eq!(hub.text("domain"), Some("docker.io"), "DEFAULT_DOMAIN");
    assert_eq!(hub.endpoint("registry").unwrap().host(), "registry-1.docker.io", "DEFAULT_ENDPOINT");
    assert_eq!(hub.texts("aliases").map(|a| a.len()), Some(1));
    assert_eq!(hub.texts("aliases").unwrap()[0], "index.docker.io");
    assert_eq!(hub.text("official-prefix"), Some("library"), "OFFICIAL_PREFIX");
    assert_eq!(hub.text("credential-key"), Some("https://index.docker.io/v1/"), "the default of podvm login");
}

/// podvm `crates/podvm-measure/src/workload.rs` `ALPINE_REF`, `KURL`,
/// `KERNEL_SHA256`.
#[test]
fn the_inputs_of_podvm_measure_come_from_the_files() {
    let ecr = service("ecr-public-registry");
    let userland = format!("{}/{}", ecr.endpoint("registry").unwrap().host(), ecr.text("guest-userland").unwrap());
    assert_eq!(
        userland,
        "public.ecr.aws/docker/library/alpine@sha256:3e9b4b680bfc9fb5269227cffbd6d42be39fbf7c0b908123913864aa4447e764"
    );
    let netboot = service("alpine-netboot");
    let kernel = format!("{}vmlinuz-virt", netboot.endpoint("netboot").unwrap().url());
    assert_eq!(kernel, "https://dl-cdn.alpinelinux.org/alpine/v3.22/releases/x86_64/netboot/vmlinuz-virt");
    assert_eq!(
        netboot.text("vmlinuz-virt-sha256"),
        Some("6b58e5d779e44e57c9efa20232da18650415eceb9d4f544e5c165c1f392c5d51")
    );
    let archive = netboot.endpoint("archive").unwrap().path().unwrap();
    assert!(archive.ends_with(&format!("alpine-netboot-{}-x86_64.tar.gz", netboot.text("release").unwrap())));
}

#[test]
fn each_sum_of_a_guest_image_is_a_sha256() {
    let ids: Vec<&str> = pod_services::of_kind("guest-image").map(|s| s.id()).collect();
    assert_eq!(
        ids,
        [
            "alpine-netboot",
            "alpine-netboot-aarch64",
            "fedora-virtio-win",
            "freedos-image",
            "microsoft-validationos",
            "microsoft-windows-eval",
            "podos-kernels"
        ]
    );
    for id in ids {
        let sums: Vec<&str> = service(id)
            .facts()
            .iter()
            .filter(|f| f.name().ends_with("sha256"))
            .filter_map(|f| f.value().as_text())
            .collect();
        assert!(!sums.is_empty(), "{id}: no sum");
        assert!(sums.iter().all(|s| is_sha256(s)), "{id}");
    }
}

/// podvm `experiments/371-validationos-stream.sh`: the VHDX is one extent
/// inside the ISO.
#[test]
fn the_vhdx_extent_lies_inside_the_iso() {
    let vos = service("microsoft-validationos");
    let fact = |name| vos.int(name).unwrap_or_else(|| panic!("no {name}"));
    let start = fact("vhdx-lba") * fact("sector-bytes");
    assert_eq!(start, 2_068_480);
    assert!(start + fact("vhdx-bytes") <= fact("iso-bytes"));
    let dos = service("freedos-image");
    assert_eq!(dos.int("image-bytes"), Some(32 << 20), "FD_IMG_BYTES");
}

/// podvm `crates/podvm-windows/src/catalog.rs`, the entry `2019`
/// (PodUtils/podvm#361): the media of `windows:2019`, and the range of the
/// watch inside the ISO.
#[test]
fn the_windows_evaluation_media_hold_the_pin_of_podvm() {
    let eval = service("microsoft-windows-eval");
    let iso = eval.endpoint("server-2019").unwrap();
    assert_eq!(
        iso.url(),
        "https://software-download.microsoft.com/download/pr/\
         17763.737.190906-2324.rs5_release_svc_refresh_SERVER_EVAL_x64FRE_en-us_1.iso"
    );
    assert_eq!(eval.int("server-2019-bytes"), Some(5_296_713_728));
    assert_eq!(
        eval.text("server-2019-sha256"),
        Some("549bca46c055157291be6c22a3aaaed8330e78ef4382c99ee82c896426a1cee1")
    );
    let fact = |name| eval.int(name).unwrap_or_else(|| panic!("no {name}"));
    let start = fact("pvd-lba") * fact("sector-bytes");
    assert_eq!(start, 32_768);
    assert!(start + fact("pvd-bytes") <= fact("server-2019-bytes"));
}

/// podvm's inventory gaps (PodUtils/podvm#263, podvm `1cb2fb1`): the
/// registry of `distroless-static`, the mirror of the measure workload, and
/// the sums of `MODULES` in `crates/podvm/src/machine/guest/kernel.rs`.
#[test]
fn the_gaps_of_podvm_s_inventory_come_from_the_files() {
    let gcr = service("gcr-registry");
    assert_eq!(gcr.endpoint("registry").unwrap().host(), "gcr.io");
    assert!(gcr.texts("images").unwrap()[0].starts_with("distroless/static-debian12:latest@sha256:"));
    let mirror = service("mirror-gcr-registry");
    assert_eq!(mirror.text("mirror-of"), Some("docker-hub-registry"));
    assert!(pod_services::get(mirror.text("mirror-of").unwrap()).is_some());
    let pin = format!("{}/{}", mirror.endpoint("registry").unwrap().host(), mirror.texts("images").unwrap()[0]);
    assert_eq!(
        pin, "mirror.gcr.io/library/alpine@sha256:3e9b4b680bfc9fb5269227cffbd6d42be39fbf7c0b908123913864aa4447e764",
        "ALPINE_MIRROR_REF"
    );
    let ecr = service("ecr-public-registry").text("guest-userland").unwrap();
    assert_eq!(pin.split_once('@').unwrap().1, ecr.split_once('@').unwrap().1, "the mirror holds the pin of ecr");
    let netboot = service("alpine-netboot");
    assert_eq!(netboot.text("kernel-release"), Some("6.12.110-0-virt"));
    for (module, sum) in [
        ("failover", "6abca214c939b70af47d83380251e0ea16a1d8e47490ddb0521e64abcad3e1a1"),
        ("net-failover", "0ede1d375546f9b177cc1d4250bc71d74e9a8444a83f5da7d1f92b7479b6c036"),
        ("virtio-net", "fd93a908f5cc37eeb446c7255d614af90ab13dcadd21ddd7bada67a77cb1d177"),
    ] {
        assert_eq!(netboot.text(&format!("module-{module}-sha256")), Some(sum), "MODULES {module}");
    }
}

/// The registry of podvm's profile `playwright-chromium`
/// (PodUtils/podvm#269): the pin of the profile, and no token.
#[test]
fn the_registry_of_playwright_holds_the_pin_of_podvm() {
    let mcr = service("mcr-registry");
    assert_eq!(mcr.endpoint("registry").unwrap().host(), "mcr.microsoft.com");
    assert!(mcr.fact("token-realm").is_none(), "/v2/ answers 200 with no challenge");
    let pin = format!("{}/{}", mcr.endpoint("registry").unwrap().host(), mcr.texts("images").unwrap()[0]);
    assert_eq!(
        pin,
        "mcr.microsoft.com/playwright:v1.65.0-noble@sha256:9beb546099e11f52d62e505537914870e01a67e0e6b00ae41da4775324e73dbe",
        "the image of playwright-chromium"
    );
}

/// The npm archive of workerd for podvm's profile `workerd-test`
/// (PodUtils/podvm#274): the pins of podvm, and the member of the binary.
#[test]
fn the_archive_of_workerd_holds_the_pins_of_podvm() {
    let w = service("cloudflare-workerd-npm");
    let archive = w.endpoint("archive").unwrap();
    assert_eq!(archive.host(), "registry.npmjs.org");
    assert!(archive.path().unwrap().ends_with(&format!("workerd-linux-64-{}.tgz", w.text("version").unwrap())));
    assert_eq!(w.text("archive-sha256"), Some("771936b71cbc88d01e5cbb2779ebabc91a5b79070b8f41d3d203973afb779c85"));
    assert_eq!(w.int("archive-bytes"), Some(43_615_013));
    assert!(w.text("archive-integrity").unwrap().starts_with("sha512-"));
    assert_eq!(w.text("bin-member"), Some("package/bin/workerd"));
    assert_eq!(w.text("bin-sha256"), Some("685acc339ac78bf7b605928c1845fef8d8a89e919b079556b571a3404b95db3e"));
    assert_eq!(w.int("bin-bytes"), Some(148_775_704));
}

/// The release archive of wasmtime for podvm's profile `wasmtime-wasi`
/// (PodUtils/podvm#275): the pins of podvm, and the member of the binary.
#[test]
fn the_archive_of_wasmtime_holds_the_pins_of_podvm() {
    let w = service("wasmtime-release");
    let version = w.text("version").unwrap();
    let archive = w.endpoint("archive").unwrap();
    assert_eq!(archive.host(), "github.com");
    assert!(archive.path().unwrap().ends_with(&format!("/v{version}/wasmtime-v{version}-x86_64-linux.tar.xz")));
    assert_eq!(w.text("archive-sha256"), Some("685466455dd42a14774a86c36c8f2e45cbb9bd6d92a850139315df60a75498a5"));
    assert_eq!(w.int("archive-bytes"), Some(11_577_424));
    assert_eq!(w.text("bin-member"), Some(format!("wasmtime-v{version}-x86_64-linux/wasmtime").as_str()));
    assert_eq!(w.text("bin-sha256"), Some("983e57573a320cf44c93ccaa571a25640cf38b15e8e14160aa7bb919336caae8"));
    assert_eq!(w.int("bin-bytes"), Some(67_964_264));
}

/// The release of podos that holds the hypervisors and the kernels.
const PODOS: &str = "podos-20261204-30d303b";

/// The static QEMU of podvm's store (PodUtils/podvm#389, PodUtils/podvm#618,
/// PodUtils/podvm#720, PodUtils/podos#8): QEMU 11.1.3 of a release of
/// PodUtils/podos, which migrates an NVMe device (the warm save of the plan
/// line, T-1035) and holds the fix of the use-after-free of
/// `address_space_translate_for_iotlb`; each archive and each binary in it by
/// its SHA-256 and its length, `qboot.rom` in the data archive, and the
/// manifest of the build of each host.
#[test]
fn the_static_qemu_is_11_1_3_with_the_migration_of_nvme() {
    let q = service("podos-qemu");
    assert_eq!(q.party(), "PodUtils");
    assert_eq!(q.text("version"), Some("11.1.3"));
    assert_eq!(q.text("release"), Some(PODOS));
    assert_eq!(q.text("nvme-commit"), Some("9d378cab537d70d9e02edc11ff6ded7266c1078e"));
    assert_eq!(q.text("fix-commit"), Some("2865bf1c5795371ef441e9029bc22566ccff8299"));
    let base = format!("/PodUtils/podos/releases/download/{PODOS}/");
    // The name of an endpoint is a word: `_` becomes `-`.
    for (file, sha, bytes, bin_sha, bin_bytes) in [
        (
            "qemu-system-x86_64",
            "041d603c42f1b0de859393f017f9a15d6482060e3c0223af8e37172103b9293e",
            6_825_228,
            "824a1fa841f2a5702d8720d93eb2d696f88f4d9c8f4379e0de677fa774a5919c",
            33_657_776,
        ),
        (
            "qemu-system-aarch64",
            "39dc93ab318bdbbd1dba775f50a8f9c8eef596968bbbf6fccaf6980513a3a9e1",
            8_223_102,
            "79e259a90ca027dc897e21138066a568661e45aa8dbb7742f8b812bd6e52940d",
            38_991_824,
        ),
        (
            "qemu-img",
            "cffa14e62afc745f5487beb70b5caa6a4814853f5bba92a03e3eeddab53c43a5",
            1_430_921,
            "e88a84357dd7f86d2f6dd7159deff4a929c6d9f030b691f378d9a59c0b7cc0ea",
            3_209_680,
        ),
    ] {
        let name = file.replace('_', "-");
        let e = q.endpoint(&name).unwrap();
        assert_eq!(e.host(), "github.com");
        assert_eq!(e.path(), Some(format!("{base}{file}-11.1.3-linux-amd64.tar.gz").as_str()), "{name}");
        assert_eq!(q.text(&format!("{name}-sha256")), Some(sha), "{name}");
        assert_eq!(q.int(&format!("{name}-bytes")), Some(bytes), "{name}");
        assert_eq!(q.text(&format!("{name}-member")), Some(format!("./bin/{file}").as_str()), "{name}");
        assert_eq!(q.text(&format!("{name}-bin-sha256")), Some(bin_sha), "{name}");
        assert_eq!(q.int(&format!("{name}-bin-bytes")), Some(bin_bytes), "{name}");
    }
    let data = q.endpoint("data").unwrap();
    assert_eq!(data.path(), Some(format!("{base}qemu-data-11.1.3-linux-amd64.tar.gz").as_str()));
    assert_eq!(q.text("data-sha256"), Some("53208302ba2b5de795e4a8537456f1a5ad1477b8a68d801cc19316d584b6a52e"));
    assert_eq!(q.int("data-bytes"), Some(18_171_657));
    assert_eq!(q.text("qboot-member"), Some("./share/qemu/qboot.rom"));
    assert_eq!(q.text("qboot-sha256"), Some("9b9dfc6c25740d6225625570d71cab6805cc9216e68c8932e343266daaeb8c4b"));
    assert_eq!(q.int("qboot-bytes"), Some(65_536));
    for host in ["amd64", "arm64"] {
        let name = format!("qemu-{host}-artifact-json");
        let path = format!("{base}qemu-{host}-artifact.json");
        assert_eq!(q.endpoint(&name).unwrap().path(), Some(path.as_str()));
        assert!(q.text(&format!("{name}-sha256")).is_some_and(is_sha256), "{name}");
    }
    // scripts/ci/static-qemu.sh fetches each archive into one bin/: the
    // archives are of an x86_64 host alone.
    assert_eq!(q.endpoints().len(), 6);
    // podos builds each hypervisor (the ruling "Ownership of the distribution").
    for old in ["static-pkgs-qemu", "static-pkgs-qemu-user", "static-pkgs-qemu-system"] {
        assert!(pod_services::get(old).is_none(), "{old}: podos holds the same bytes");
    }
    assert!(pod_services::get("hermeticbuild-qemu").is_none(), "QEMU 11.0.0 cannot save an NVMe device");
    assert!(pod_services::get("pkgforge-qemu").is_none(), "QEMU 9.2.0 has no fix of the use-after-free");
}

/// Each endpoint of a service of QEMU 11.1.3 of podos for a host (`-amd64`,
/// `-arm64`): the archive of the release, its SHA-256 and length, its member
/// `./bin/NAME`, and the SHA-256 and the length of the binary.
fn holds_each_host(id: &str, files: &[&str]) {
    let s = service(id);
    assert_eq!(s.text("release"), Some(PODOS), "{id}");
    assert_eq!(s.text("version"), Some("11.1.3"), "{id}");
    let mut names = Vec::new();
    for host in ["amd64", "arm64"] {
        for file in files {
            let name = format!("{}-{host}", file.replace('_', "-"));
            let e = s.endpoint(&name).unwrap_or_else(|| panic!("{id}: no endpoint {name}"));
            let path = format!("/PodUtils/podos/releases/download/{PODOS}/{file}-11.1.3-linux-{host}.tar.gz");
            assert_eq!((e.host(), e.path()), ("github.com", Some(path.as_str())), "{name}");
            assert!(s.text(&format!("{name}-sha256")).is_some_and(is_sha256), "{name}");
            assert!(s.int(&format!("{name}-bytes")).is_some_and(|b| b > 1_000_000), "{name}");
            assert_eq!(s.text(&format!("{name}-member")), Some(format!("./bin/{file}").as_str()), "{name}");
            assert!(s.text(&format!("{name}-bin-sha256")).is_some_and(is_sha256), "{name}");
            assert!(s.int(&format!("{name}-bin-bytes")).is_some_and(|b| b > 3_000_000), "{name}");
            names.push(name);
        }
    }
    assert_eq!(s.endpoints().iter().map(|e| e.name()).collect::<Vec<_>>(), names, "{id}");
}

/// PodUtils/podvm#720: the 9 qemu-user emulators and the 4 emulators of the
/// foreign guests, each for an amd64 and an arm64 host, with the pins of two
/// of them.
#[test]
fn the_qemu_user_and_the_foreign_guests_have_each_host() {
    let user = ["qemu-aarch64", "qemu-arm", "qemu-i386", "qemu-loongarch64", "qemu-ppc64", "qemu-ppc64le"];
    let user = [&user[..], &["qemu-riscv64", "qemu-s390x", "qemu-x86_64"]].concat();
    holds_each_host("podos-qemu-user", &user);
    let system = ["qemu-system-riscv64", "qemu-system-loongarch64", "qemu-system-ppc64", "qemu-system-s390x"];
    holds_each_host("podos-qemu-system", &system);
    let u = service("podos-qemu-user");
    assert_eq!(
        u.text("qemu-aarch64-arm64-sha256"),
        Some("ca4ebed84b463f552103631801e777987347d070a3b4698e0a6a2f944adb5486")
    );
    assert_eq!(u.int("qemu-aarch64-arm64-bytes"), Some(2_128_328));
    let g = service("podos-qemu-system");
    assert_eq!(
        g.text("qemu-system-loongarch64-amd64-sha256"),
        Some("3a122323d56ac1a6e49e3d4287eece4bca85a9aa9b8e9919ef21c918dc9bfe7a")
    );
    assert_eq!(g.int("qemu-system-loongarch64-amd64-bytes"), Some(6_037_300));
}

/// PodUtils/podvm#742: the variants `qemu-pcache` (the qemu-user emulators
/// with the persistent translation cache, an x86_64 host alone) and
/// `qemu-pcid` (`qemu-system-x86_64` with the PCID patch of TCG, each host),
/// each with `qemu-img`, the data archive and the manifest of each host.
#[test]
fn the_variants_pcache_and_pcid_of_podos_have_their_manifests() {
    let base = format!("/PodUtils/podos/releases/download/{PODOS}/");
    let user = ["aarch64", "arm", "i386", "loongarch64", "ppc64", "ppc64le", "riscv64", "s390x", "x86_64"];
    for (id, hosts, binaries) in [
        ("podos-qemu-pcache", &["amd64"][..], &user[..]),
        ("podos-qemu-pcid", &["amd64", "arm64"][..], &["system-x86_64"][..]),
    ] {
        let s = service(id);
        let target = id.trim_start_matches("podos-");
        assert_eq!((s.text("version"), s.text("release")), (Some("11.1.3"), Some(PODOS)), "{id}");
        let mut count = 0;
        for host in hosts {
            for bin in binaries.iter().chain(&["img"]) {
                let name = format!("qemu-{}-{host}", bin.replace('_', "-"));
                let path = format!("{base}{target}-{bin}-11.1.3-linux-{host}.tar.gz");
                assert_eq!(s.endpoint(&name).map(|e| e.path()), Some(Some(path.as_str())), "{id} {name}");
                let member = format!("./bin/qemu-{bin}");
                assert_eq!(s.text(&format!("{name}-member")), Some(member.as_str()), "{id} {name}");
                count += 1;
            }
            let data = format!("{base}{target}-data-11.1.3-linux-{host}.tar.gz");
            assert_eq!(s.endpoint(&format!("data-{host}")).map(|e| e.path()), Some(Some(data.as_str())), "{id}");
            let manifest = format!("{target}-{host}-artifact-json");
            let path = format!("{base}{target}-{host}-artifact.json");
            assert_eq!(s.endpoint(&manifest).map(|e| e.path()), Some(Some(path.as_str())), "{id}");
            count += 2;
        }
        assert_eq!(s.endpoints().len(), count, "{id}");
        for e in s.endpoints() {
            assert!(s.text(&format!("{}-sha256", e.name())).is_some_and(is_sha256), "{id} {}", e.name());
            assert!(s.int(&format!("{}-bytes", e.name())).is_some_and(|b| b > 0), "{id} {}", e.name());
            assert!(s.watches().iter().any(|w| w.arg("endpoint").and_then(|v| v.as_text()) == Some(e.name())));
        }
    }
    let pcid = service("podos-qemu-pcid");
    assert_eq!(
        pcid.text("qemu-system-x86-64-amd64-sha256"),
        Some("ae2ab8e60fb036c02fb60cadae4694e663d89ff9560fcfbfee7720d8f93d34b1")
    );
    // The qemu-img of the variant qemu-pcid is the qemu-img of podos-qemu.
    assert_eq!(pcid.text("qemu-img-amd64-sha256"), service("podos-qemu").text("qemu-img-sha256"));
}

/// PodUtils/podvm#720: the static Node.js 26.14.0 of the unkernel tier, with
/// JSPI and memory64 of WebAssembly, for each host.
#[test]
fn the_static_node_is_26_14_0_for_each_host() {
    let n = service("static-pkgs-node");
    assert_eq!(n.text("version"), Some("26.14.0"));
    assert_eq!(n.text("release"), Some("node-26.14.0"));
    assert_eq!(n.bool("jspi"), Some(true));
    assert_eq!(n.bool("memory64"), Some(true));
    for (host, sha, bytes) in [
        ("amd64", "ebfdae118502340fc5d99c6cf0696e782f6d7a96c3f31e470179a9fcf00f611d", 46_173_135),
        ("arm64", "4b9cdbd7ef6756a5196b3220f4df9d75a0bad1dd408c7f1d6c5ba2fcb989bf7d", 46_249_955),
    ] {
        let name = format!("node-{host}");
        let path = format!("/PodUtils/static-pkgs/releases/download/node-26.14.0/node-26.14.0-linux-{host}.tar.gz");
        assert_eq!(n.endpoint(&name).unwrap().path(), Some(path.as_str()));
        assert_eq!(n.text(&format!("{name}-sha256")), Some(sha));
        assert_eq!(n.int(&format!("{name}-bytes")), Some(bytes));
        assert_eq!(n.text(&format!("{name}-member")), Some("./bin/node"));
        assert!(n.text(&format!("{name}-bin-sha256")).is_some_and(is_sha256));
    }
}

/// PodUtils/podvm#720 and PodUtils/podos#5: the kernels of podos for the
/// unkernel, TCG, PVM and UML guests, each file by its SHA-256 and its
/// length, and a watch that follows the newest release of podos.
#[test]
fn the_kernels_of_podos_are_of_one_release() {
    let k = service("podos-kernels");
    let release = PODOS;
    assert_eq!(k.text("release"), Some(release));
    assert_eq!(k.text("commit"), Some("30d303b7eaf84dac8164c7b1f0c62965ae2fccd8"));
    let kernels = ["tcg-arm64-Image", "tcg-riscv64-Image", "tcg-loongarch64-vmlinux", "tcg-ppc64le-vmlinux"];
    let kernels = [&kernels[..], &["tcg-s390x-bzImage", "pvm-guest-bzImage", "uml-linux", "uml-smp-linux"]].concat();
    let kernels = [&kernels[..], &["uml-smp-bbr3-linux"]].concat();
    // Each kernel target has its manifest TARGET-artifact.json (PodUtils/podos#8).
    let target = |kernel: &&str| kernel.rsplit_once('-').map(|(t, _)| format!("{t}-artifact.json")).unwrap();
    let mut files: Vec<String> = ["unkernel.wasm", "alpine.erofs", "debian.erofs", "distros.json", "pvm-guest-vmlinux"]
        .iter()
        .map(|f| f.to_string())
        .collect();
    files.extend(kernels.iter().flat_map(|k| [k.to_string(), target(k)]));
    for file in &files {
        let name = file.replace('.', "-").to_lowercase();
        let path = format!("/PodUtils/podos/releases/download/{release}/{file}");
        assert_eq!(k.endpoint(&name).unwrap().path(), Some(path.as_str()), "{name}");
        assert!(k.text(&format!("{name}-sha256")).is_some_and(is_sha256), "{name}");
        assert!(k.int(&format!("{name}-bytes")).is_some_and(|b| b > 0), "{name}");
    }
    assert_eq!(k.endpoints().len(), files.len());
    // podvm's local table of the unkernel bundle (PodUtils/podvm#742).
    assert_eq!(
        k.text("unkernel-wasm-sha256"),
        Some("fd5d8756e24d4cefb052221e18088bb0837e98b0b85929e56ada6c9e2647ce75")
    );
    assert_eq!(k.int("unkernel-wasm-bytes"), Some(12_731_661));
    assert_eq!(k.text("distros-json-sha256"), Some("db8afda8b82848f88a0f09478d88d7eda35cbc38bc6814a454fa3bf176af92e8"));
    assert_eq!((k.int("abi"), k.text("distros-base")), (Some(5), Some("base-9fb98952f887fdb2")));
    assert_eq!(k.text("debian-erofs-sha256"), Some("3287d779063081d036e1e616ef0b41c601736ad46ad778ad048644a26eaa7450"));
    assert_eq!(
        k.text("uml-smp-linux-sha256"),
        Some("76af2c710f02412da693a8eff577ccd6d4c37929d72e6600c7a47f3fb4baaa5c")
    );
    assert_eq!(k.int("uml-linux-bytes"), Some(12_247_792));
    assert_eq!(
        (k.text("uml-linux-release"), k.text("artifact-schema")),
        (Some("7.3.7-podos"), Some("podos-artifact-1"))
    );
    // Each release of podos is a prerelease: the watch reads the tags podos-*.
    let watch = k.watches().iter().find(|w| w.kind() == "github-release").expect("a github-release watch");
    let arg = |name| watch.arg(name).and_then(|v| v.as_text());
    assert_eq!((arg("repo"), arg("fact"), arg("prefix")), (Some("PodUtils/podos"), Some("release"), Some("podos-")));
    assert_eq!(watch.arg("max-age-days").and_then(|v| v.as_int()), Some(0));
}

/// The aarch64 netboot of Alpine for podvm's arm64 guest
/// (PodUtils/podvm#394): the release of the x86_64 pin and podvm's sums.
#[test]
fn the_aarch64_netboot_holds_the_pins_of_podvm() {
    let arm = service("alpine-netboot-aarch64");
    assert_eq!(arm.text("release"), service("alpine-netboot").text("release"));
    let archive = arm.endpoint("archive").unwrap().path().unwrap();
    assert!(archive.ends_with(&format!("/aarch64/alpine-netboot-{}-aarch64.tar.gz", arm.text("release").unwrap())));
    assert_eq!(
        arm.text("vmlinuz-virt-sha256"),
        Some("dd37c4460f933ec909ff022c34944ff7e1a5300aff99750e3bdc02cd4074c332")
    );
    assert_eq!(
        arm.text("modloop-virt-sha256"),
        Some("da142869626ec9d4543ab46482af10b5ff2c8c1c2e01068ddf32360316a06218")
    );
    assert_eq!(arm.int("archive-bytes"), Some(341_396_208));
}

/// PodUtils/podvm#604: the archive of gVisor `release-20261102.0` for each
/// host, podvm's pin of the x86_64 one, and each member of the runsc tier
/// by its SHA-256 and its length.
#[test]
fn the_gvisor_release_pins_runsc_and_gvisor_bin_for_each_host() {
    let g = service("gvisor-release");
    assert_eq!((g.kind(), g.text("version"), g.text("licence")), ("tool", Some("20261102.0"), Some("Apache-2.0")));
    let members = g.texts("members").expect("the members");
    assert_eq!(members.first().map(|m| m.as_ref()), Some("runsc"));
    assert_eq!(members.iter().filter(|m| m.starts_with("gvisor-bin/")).count(), 6);
    for (host, arch) in [("amd64", "x86_64"), ("arm64", "aarch64")] {
        let name = format!("archive-{host}");
        let path = format!("/gvisor/releases/release/20261102/{arch}/gvisor.tar.bz2");
        let archive = g.endpoint(&name).unwrap();
        assert_eq!((archive.host(), archive.path()), ("storage.googleapis.com", Some(path.as_str())));
        assert!(g.text(&format!("{name}-sha256")).is_some_and(is_sha256), "{name}");
        assert_eq!(g.text(&format!("{name}-sha512")).map(str::len), Some(128), "{name}");
        // The mirror of a release of podcrates (T-1905, C1076): the same
        // bytes, under the name of the release.
        let mirror = g.endpoint(&format!("mirror-{host}")).unwrap();
        let path = format!("/PodUtils/podcrates/releases/download/v0.88.0/gvisor-20261102.0-{arch}.tar.bz2");
        assert_eq!((mirror.host(), mirror.path()), ("github.com", Some(path.as_str())));
        for member in members.iter() {
            let fact = format!("{host}-{}", member.replace(['/', '_'], "-"));
            assert!(g.text(&format!("{fact}-sha256")).is_some_and(is_sha256), "{fact}");
            assert!(g.int(&format!("{fact}-bytes")).is_some_and(|b| b > 0), "{fact}");
        }
    }
    let licence = g.endpoint("licence-file").unwrap();
    assert_eq!(licence.path(), Some("/gvisor/gvisor/release-20261102.0/LICENSE"));
    assert!(g.text("licence-file-sha256").is_some_and(is_sha256));
    // podvm's pin (PodUtils/podvm@T-2009).
    assert_eq!(
        g.text("archive-amd64-sha256"),
        Some("6f6b1a8f0f4665a403238135167d0d990bfaeaff5544abf68f5e0d822b35484a")
    );
    assert_eq!(g.int("archive-amd64-bytes"), Some(75_332_313));
    assert_eq!(g.text("arm64-runsc-sha256"), Some("cbca2f059fdbfd3563d7d7c10b4d77d534aaaa1f524ddb47d76b36285acc6499"));
}
