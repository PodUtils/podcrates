//! The services of podos that podvm takes: the static QEMU of its store,
//! its variants and the kernels (PodUtils/podvm#720, PodUtils/podos#8).

use pod_services::Service;

fn service(id: &str) -> &'static Service {
    pod_services::get(id).unwrap_or_else(|| panic!("no service {id}"))
}

fn is_sha256(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The release of podos that holds the hypervisors and the kernels.
const PODOS: &str = "podos-20261204-30d303b";

/// The release of podos that holds the QEMU emulators of the store, the data
/// archive and the emulators of the foreign guests: its `-netdev user` has the
/// option `host-loopback=off` (PodUtils/podvm#811).
const QEMU: &str = "podos-20261209-fdc1262";

/// The release of podos that holds the kernels and the images.
const KERNELS: &str = "podos-20261226-54e6f35";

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
    assert_eq!(q.text("release"), Some(QEMU));
    assert_eq!(q.text("nvme-commit"), Some("9d378cab537d70d9e02edc11ff6ded7266c1078e"));
    assert_eq!(q.text("fix-commit"), Some("2865bf1c5795371ef441e9029bc22566ccff8299"));
    let base = format!("/PodUtils/podos/releases/download/{QEMU}/");
    // The name of an endpoint is a word: `_` becomes `-`.
    for (file, sha, bytes, bin_sha, bin_bytes) in [
        (
            "qemu-system-x86_64",
            "8b0dcfc1f96d3734fe5ea794f7851d4561d04fcabdae3d1b6382e0faff46f4ce",
            6_826_214,
            "d7f20dc4c26c3c482459c37261f008cf0cb75cada12c8072788dd79fe8e1f5f5",
            33_657_872,
        ),
        (
            "qemu-system-aarch64",
            "be1d775e44c5df1324b38a3ad3993c47637e5630817b948aae75dc96960e3a1e",
            8_224_255,
            "a34ee1753629d6044e3f110c928ba2fe526a9c81345931bb94f136b28d60491d",
            38_991_920,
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
fn holds_each_host(id: &str, release: &str, files: &[&str]) {
    let s = service(id);
    assert_eq!(s.text("release"), Some(release), "{id}");
    assert_eq!(s.text("version"), Some("11.1.3"), "{id}");
    let mut names = Vec::new();
    for host in ["amd64", "arm64"] {
        for file in files {
            let name = format!("{}-{host}", file.replace('_', "-"));
            let e = s.endpoint(&name).unwrap_or_else(|| panic!("{id}: no endpoint {name}"));
            let path = format!("/PodUtils/podos/releases/download/{release}/{file}-11.1.3-linux-{host}.tar.gz");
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
    holds_each_host("podos-qemu-user", PODOS, &user);
    let system = ["qemu-system-riscv64", "qemu-system-loongarch64", "qemu-system-ppc64", "qemu-system-s390x"];
    holds_each_host("podos-qemu-system", QEMU, &system);
    let u = service("podos-qemu-user");
    assert_eq!(
        u.text("qemu-aarch64-arm64-sha256"),
        Some("ca4ebed84b463f552103631801e777987347d070a3b4698e0a6a2f944adb5486")
    );
    assert_eq!(u.int("qemu-aarch64-arm64-bytes"), Some(2_128_328));
    let g = service("podos-qemu-system");
    // The two services are of one build (the option `host-loopback=off`).
    let q = service("podos-qemu");
    assert_eq!(g.text("commit"), Some("fdc1262802d837ed466e36795a6def9ec0fe103f"));
    assert_eq!(g.text("commit"), q.text("commit"));
    assert_eq!(g.text("release"), q.text("release"));
    assert_eq!(
        g.text("qemu-system-loongarch64-amd64-sha256"),
        Some("ec957250802f5002688cf954b1fdd5d77dd2dca7b8188d65687a176a5ea78ca4")
    );
    assert_eq!(g.int("qemu-system-loongarch64-amd64-bytes"), Some(6_037_542));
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
    let release = KERNELS;
    assert_eq!(k.text("release"), Some(release));
    assert_eq!(k.text("commit"), Some("54e6f3583efab2038bd089045e15559fde4013d9"));
    let kernels = ["tcg-arm64-Image", "tcg-riscv64-Image", "tcg-loongarch64-vmlinux", "tcg-ppc64le-vmlinux"];
    let kernels = [&kernels[..], &["tcg-s390x-bzImage", "pvm-guest-bzImage", "uml-smp-linux"]].concat();
    let kernels = [&kernels[..], &["uml-smp-bbr3-linux"]].concat();
    assert_eq!(k.text("uml-ptrace-cmdline"), Some("seccomp=never"));
    assert!(k.endpoint("uml-linux").is_none() && k.endpoint("uml-artifact-json").is_none());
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
    // The native kernels and the agent-box images: native_kernels_and_agent_box_are_pinned.
    assert_eq!(k.endpoints().len(), files.len() + 29);
    // podvm's local table of the unkernel bundle (PodUtils/podvm#742).
    assert_eq!(
        k.text("unkernel-wasm-sha256"),
        Some("c34303d9b0f84f619e99645e7f633f2f682d9c8c11da468a59295cc24f62ec17")
    );
    assert_eq!(k.int("unkernel-wasm-bytes"), Some(16_713_986));
    assert_eq!(k.text("distros-json-sha256"), Some("e42252600e7de3e024e51c04c75a459ba4b014abbe43dc7fc582245f6d91d9f3"));
    assert_eq!((k.int("abi"), k.text("distros-base")), (Some(9), Some("base-368e0adeecc01e80")));
    assert_eq!(k.text("debian-erofs-sha256"), Some("15c80aff5089bf6cbcd82964bcecafa1bea5086aa526170bcbd4974b947cdf78"));
    assert_eq!(
        k.text("uml-smp-linux-sha256"),
        Some("10532c368f4472f21ab6b18866b2957e2dc4cceb5426be6e4f02b56bf79dba53")
    );
    assert_eq!(k.int("uml-smp-linux-bytes"), Some(22_810_672));
    assert_eq!(
        (k.text("uml-linux-release"), k.text("artifact-schema")),
        (Some("7.4.0-podos"), Some("podos-artifact-2"))
    );
    // A release of podos can be a prerelease: the watch reads the tags podos-*.
    let watch = k.watches().iter().find(|w| w.kind() == "github-release").expect("a github-release watch");
    let arg = |name| watch.arg(name).and_then(|v| v.as_text());
    assert_eq!((arg("repo"), arg("fact"), arg("prefix")), (Some("PodUtils/podos"), Some("release"), Some("podos-")));
    assert_eq!(watch.arg("max-age-days").and_then(|v| v.as_int()), Some(0));
}

/// GitHub #308: the native kernels of podos with their configs (the role
/// `kconfig` of `pod_release::manifest::Role`) and manifests, and the
/// agent-box images of amd64 and arm64 with the result of each rung, each
/// by its SHA-256 and its length; a watch for each file, and a range watch
/// of the start of each large image.
#[test]
fn native_kernels_and_agent_box_are_pinned() {
    let k = service("podos-kernels");
    let base = format!("/PodUtils/podos/releases/download/{KERNELS}/");
    let name = |file: &str| file.replace(['.', '_'], "-").to_lowercase();
    let mut files = Vec::new();
    for (target, kernel) in [("native-x86_64", "bzImage"), ("native-arm64", "Image")] {
        files.extend([format!("{target}-{kernel}"), format!("{target}-artifact.json")]);
        let config = format!("{target}-config");
        let e = k.endpoint(&name(&config)).unwrap_or_else(|| panic!("no endpoint of {config}"));
        assert_eq!(e.role(), Some("kconfig"), "{config}");
        files.push(config);
    }
    let images = ["oci.tar", "erofs", "ext4.zst"];
    for profile in ["agent-box", "agent-box-dev"] {
        for (arch, rungs) in [("amd64", &["container", "kvm", "tcg", "uml"][..]), ("arm64", &["tcg"][..])] {
            files.extend(images.iter().map(|i| format!("{profile}-{arch}.{i}")));
            files.extend(rungs.iter().map(|r| format!("{profile}-{arch}-{r}.json")));
        }
    }
    files.push("SHA256SUMS".to_string());
    assert_eq!(files.len(), 29);
    for file in &files {
        let n = name(file);
        let path = format!("{base}{file}");
        assert_eq!(k.endpoint(&n).map(|e| e.path()), Some(Some(path.as_str())), "{n}");
        assert!(k.text(&format!("{n}-sha256")).is_some_and(is_sha256), "{n}");
        assert!(k.int(&format!("{n}-bytes")).is_some_and(|b| b > 0), "{n}");
        let watch = k.watches().iter().find(|w| w.arg("endpoint").and_then(|v| v.as_text()) == Some(n.as_str()));
        let watch = watch.unwrap_or_else(|| panic!("no watch of {n}"));
        let fact = watch.arg("fact").and_then(|v| v.as_text());
        if file.starts_with("agent-box-") && images.iter().any(|i| file.ends_with(i)) {
            // A range read of the start: the full image is too large for each run.
            assert_eq!(fact, Some(format!("{n}-head-sha256").as_str()), "{n}");
            assert!(k.text(&format!("{n}-head-sha256")).is_some_and(is_sha256), "{n}");
            assert_eq!(watch.arg("bytes").and_then(|v| v.as_text()), Some("head-bytes"), "{n}");
        } else {
            assert_eq!(fact, Some(format!("{n}-sha256").as_str()), "{n}");
        }
        assert_eq!(watch.arg("length").and_then(|v| v.as_text()), Some(format!("{n}-bytes").as_str()), "{n}");
    }
    assert_eq!((k.int("head-start"), k.int("head-bytes")), (Some(0), Some(65_536)));
    assert_eq!(k.text("native-linux-release"), Some("7.4.0-podos"));
    assert_eq!(
        (k.text("agent-box-profile"), k.text("agent-box-snapshot")),
        (Some("default"), Some("20261201T000000Z"))
    );
    assert_eq!(
        k.text("native-x86-64-bzimage-sha256"),
        Some("c8c04cccf1d8f6a1fef808d5bb68c7708d822cc626fa4598cbbc49a53745f1f4")
    );
    assert_eq!(k.int("native-arm64-image-bytes"), Some(64_752_128));
    assert_eq!(
        k.text("agent-box-amd64-erofs-sha256"),
        Some("05a246d7ba7f97188b6266dbd998ebe09dd12f6745c1a9ceac363630662702c6")
    );
    assert_eq!(k.int("agent-box-arm64-oci-tar-bytes"), Some(538_419_200));
    assert_eq!(k.text("agent-box-dev-profile"), Some("dev"));
    assert_eq!(k.int("agent-box-dev-arm64-oci-tar-bytes"), Some(1_104_087_040));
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

/// PodUtils/podvm#767: the emulators arm64emu-user (`arm64chroot`, an amd64
/// and an arm64 host) and r64m (an arm64 host) of the release `PODOS`, each
/// archive by its SHA-256 and its length from the `SHA256SUMS` of the release.
#[test]
fn the_emulators_arm64emu_user_and_r64m_hold_their_pins() {
    let s = service("podos-emulators");
    assert_eq!((s.party(), s.text("release")), ("PodUtils", Some(PODOS)));
    assert_eq!(s.text("arm64emu-user-version"), Some("1.6.0-178-g90fe88c"));
    assert_eq!(s.text("r64m-version"), Some("0.2.0-alpha.1"));
    let base = format!("/PodUtils/podos/releases/download/{PODOS}/");
    let a = "arm64emu-user-1.6.0-178-g90fe88c-linux";
    let r = "r64m-0.2.0-alpha.1-linux";
    let rows = [
        (
            "arm64emu-user-amd64",
            format!("{a}-amd64.tar.gz"),
            "8f2f8ad931eb7f2a8f8e7e57c3c13ef8b116016ea336ab9f756b6ad44f32e05a",
            472_973,
            "./bin/arm64chroot",
        ),
        (
            "arm64emu-user-arm64",
            format!("{a}-arm64.tar.gz"),
            "96eff0ba3c2f4fa4f461ac1776924d97404aec52964f8506db04f7c4854712a7",
            431_312,
            "./bin/arm64chroot",
        ),
        (
            "r64m-arm64",
            format!("{r}-arm64.tar.gz"),
            "056128bfe1670c877f6431ff625865c9622bd86abbed60cc5c660cab84c23326",
            588_229,
            "./bin/r64m",
        ),
    ];
    let names: Vec<_> = s.endpoints().iter().map(|e| e.name()).collect();
    assert_eq!(names, rows.iter().map(|r| r.0).collect::<Vec<_>>());
    for (name, file, sha, bytes, member) in rows {
        let path = format!("{base}{file}");
        let e = s.endpoint(name).unwrap();
        assert_eq!((e.host(), e.path()), ("github.com", Some(path.as_str())), "{name}");
        assert_eq!(s.text(&format!("{name}-sha256")), Some(sha), "{name}");
        assert_eq!(s.int(&format!("{name}-bytes")), Some(bytes), "{name}");
        assert_eq!(s.text(&format!("{name}-member")), Some(member), "{name}");
        assert!(s.text(&format!("{name}-bin-sha256")).is_some_and(is_sha256), "{name}");
        assert!(s.int(&format!("{name}-bin-bytes")).is_some_and(|b| b > 500_000), "{name}");
    }
}
