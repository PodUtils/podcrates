use super::cloud::{AZURE_TAG, TABLE, cloud};
use super::*;

fn ns(text: &str) -> Vec<String> {
    resolv(text).nameservers.iter().map(Nameserver::to_string).collect()
}

/// The text of systemd-resolved's stub, of a cloud VM, and of a host with
/// the lines of each kind.
#[test]
fn the_resolver_gives_the_nameservers_in_order_with_search_and_options() {
    let stub = "# This is /run/systemd/resolve/stub-resolv.conf managed by man:systemd-resolved(8).\n\
                # Do not edit.\n\
                nameserver 127.0.0.53\n\
                options edns0 trust-ad\n\
                search .\n";
    let r = resolv(stub);
    assert_eq!(ns(stub), ["127.0.0.53"]);
    assert_eq!(r.options, ["edns0", "trust-ad"]);
    assert_eq!(r.search, ["."]);
    assert_eq!(r.invalid, 0);

    let host = "; a comment of the old form\n\
                \t# nameserver 9.9.9.9\n\
                domain corp.example\n\
                nameserver 192.0.2.53   # the office\n\
                nameserver\t2001:db8::53\n\
                nameserver fe80::1%eth0\n\
                nameserver 198.51.100.1\n\
                search a.example b.example # the last line wins\n\
                options ndots:2\n\
                options timeout:1 attempts:3\n\
                sortlist 130.155.160.0/255.255.240.0\n";
    let r = resolv(host);
    assert_eq!(ns(host), ["192.0.2.53", "2001:db8::53", "fe80::1%eth0", "198.51.100.1"]);
    assert_eq!(r.nameservers[2].zone.as_deref(), Some("eth0"));
    assert_eq!(r.used().len(), MAXNS);
    assert_eq!(r.used()[2].to_string(), "fe80::1%eth0");
    assert_eq!(r.search, ["a.example", "b.example"]);
    assert_eq!(r.options, ["ndots:2", "timeout:1", "attempts:3"]);
}

#[test]
fn a_malformed_nameserver_line_is_counted_and_passed_over() {
    let text = "nameserver\nnameserver 192.0.2.300\nnameserver example.com\nnameserver 192.0.2.1%eth0\n\
                nameserver fe80::1%\nnameservers 192.0.2.2\nnameserver 192.0.2.3\n";
    let r = resolv(text);
    assert_eq!(ns(text), ["192.0.2.3"]);
    assert_eq!(r.invalid, 5);
    assert_eq!(resolv(""), Resolv::default());
    // A `domain` line after a `search` line sets the list again.
    assert_eq!(resolv("search a.example b.example\ndomain c.example\n").search, ["c.example"]);
}

/// The hex of an IPv4 address as `/proc/net/route` of this host prints it.
fn hex4(ip: [u8; 4]) -> String {
    format!("{:08X}", u32::from_ne_bytes(ip))
}

fn v4_line(dev: &str, dest: [u8; 4], gw: [u8; 4], flags: u32, metric: u32, mask: [u8; 4]) -> String {
    format!("{dev}\t{}\t{}\t{flags:04X}\t0\t0\t{metric}\t{}\t0\t0\t0\n", hex4(dest), hex4(gw), hex4(mask))
}

const HEAD4: &str = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n";

/// A cloud VM: a default route through a gateway, the subnet, the link to
/// the metadata service, a docker bridge that is down, a reject route.
#[test]
fn the_routes_of_ipv4_give_the_connected_nets() {
    let text = [
        HEAD4.to_string(),
        v4_line("eth0", [0, 0, 0, 0], [10, 0, 0, 1], 0x0003, 100, [0, 0, 0, 0]),
        v4_line("eth0", [10, 0, 0, 0], [0, 0, 0, 0], 0x0001, 100, [255, 255, 255, 0]),
        v4_line("eth0", [169, 254, 169, 254], [10, 0, 0, 1], 0x0007, 100, [255, 255, 255, 255]),
        v4_line("docker0", [172, 17, 0, 0], [0, 0, 0, 0], 0x0000, 0, [255, 255, 0, 0]),
        v4_line("lo", [192, 0, 2, 0], [0, 0, 0, 0], 0x0201, 0, [255, 255, 255, 0]),
        v4_line("wg0", [100, 64, 0, 0], [0, 0, 0, 0], 0x0001, 0, [255, 192, 0, 0]),
        // A mask with a hole, a short line, a word that is not hex.
        v4_line("eth1", [10, 1, 0, 0], [0, 0, 0, 0], 0x0001, 0, [255, 0, 255, 0]),
        "eth1\t0000010A\t00000000\n".to_string(),
        "eth1\tZZZZZZZZ\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n".to_string(),
    ]
    .concat();
    let routes = routes_v4(&text);
    assert_eq!(routes.len(), 6, "{routes:?}");
    assert!(routes[0].is_default() && !routes[0].is_connected());
    assert_eq!(routes[0].gateway, Some(IpAddr::from([10, 0, 0, 1])));
    assert_eq!(routes[0].metric, 100);
    let nets: Vec<String> = connected(&routes).iter().map(Route::to_string).collect();
    assert_eq!(nets, ["10.0.0.0/24 dev eth0", "100.64.0.0/10 dev wg0"]);
    assert_eq!(routes[2].to_string(), "169.254.169.254/32 dev eth0 via 10.0.0.1");
    assert!(routes_v4(HEAD4).is_empty());
    assert!(routes_v4("").is_empty());
}

const Z: &str = "00000000000000000000000000000000";

fn v6_line(dest: &str, prefix: u8, hop: &str, metric: u32, flags: u32, dev: &str) -> String {
    format!("{dest} {prefix:02x} {Z} 00 {hop} {metric:08x} 00000001 00000000 {flags:08x} {dev:>8}\n")
}

/// A host with a default route through a link-local router, its prefix by
/// router advertisement, the link-local net, the local table's own
/// address, a cache entry, and the "unreachable" entry of `lo`.
#[test]
fn the_routes_of_ipv6_give_the_connected_nets() {
    let text = [
        v6_line(Z, 0, "fe800000000000000000000000000001", 1024, 0x0045_0003, "eth0"),
        v6_line("20010db8000100000000000000000000", 64, Z, 256, 0x0040_0001, "eth0"),
        v6_line("fe800000000000000000000000000000", 64, Z, 256, 0x0000_0001, "eth0"),
        v6_line("20010db8000100000000000000000042", 128, Z, 0, 0x8020_0001, "eth0"),
        v6_line("20010db8000200000000000000000007", 128, Z, 0, 0x0100_0001, "eth0"),
        v6_line("fd7a115ca1e000000000000000000000", 48, Z, 256, 0x0000_0001, "tailscale0"),
        v6_line(Z, 0, Z, u32::MAX, 0x0020_0200, "lo"),
        v6_line("00000000000000000000000000000001", 128, Z, 0, 0x8020_0001, "lo"),
        // A prefix past 128, a short address, a short line.
        v6_line("20010db8000300000000000000000000", 0x81, Z, 0, 1, "eth1"),
        "20010db8 40 ".to_string() + Z + " 00 " + Z + " 00000000 00000001 00000000 00000001 eth1\n",
        format!("{Z} 00 {Z}\n"),
    ]
    .concat();
    let routes = routes_v6(&text);
    assert_eq!(routes.len(), 8, "{routes:?}");
    assert!(routes[0].is_default());
    assert_eq!(routes[0].gateway, Some("fe80::1".parse().unwrap()));
    assert_eq!(routes[0].metric, 1024);
    assert!(!routes[6].is_default(), "the reject entry of lo is no default route");
    let nets: Vec<String> = connected(&routes).iter().map(Route::to_string).collect();
    assert_eq!(nets, ["2001:db8:1::/64 dev eth0", "fe80::/64 dev eth0", "fd7a:115c:a1e0::/48 dev tailscale0"]);
    assert!(routes_v6("").is_empty());
}

fn dmi(f: impl FnOnce(&mut Dmi)) -> Dmi {
    let mut d = Dmi::default();
    f(&mut d);
    d
}

/// The DMI words of the VMs of each cloud, as each writes them, and of hosts
/// that are no cloud.
#[test]
fn the_dmi_files_name_the_cloud() {
    let cases: Vec<(Dmi, Option<Cloud>)> = vec![
        (dmi(|d| d.sys_vendor = "Amazon EC2".into()), Some(Cloud::Aws)),
        (dmi(|d| (d.sys_vendor, d.bios_version) = ("Xen".into(), "4.11.amazon".into())), Some(Cloud::Aws)),
        (dmi(|d| d.bios_vendor = "Amazon EC2".into()), Some(Cloud::Aws)),
        (dmi(|d| (d.sys_vendor, d.product_name) = ("Google".into(), "Google Compute Engine".into())), Some(Cloud::Gcp)),
        (
            dmi(|d| {
                d.sys_vendor = "Microsoft Corporation".into();
                d.product_name = "Virtual Machine".into();
                d.chassis_asset_tag = AZURE_TAG.into();
            }),
            Some(Cloud::Azure),
        ),
        (dmi(|d| (d.sys_vendor, d.product_name) = ("Microsoft Corporation".into(), "Virtual Machine".into())), None),
        (dmi(|d| (d.sys_vendor, d.chassis_asset_tag) = ("QEMU".into(), "OracleCloud.com".into())), Some(Cloud::Oci)),
        (
            dmi(|d| (d.sys_vendor, d.product_name) = ("Alibaba Cloud".into(), "Alibaba Cloud ECS".into())),
            Some(Cloud::Alibaba),
        ),
        (dmi(|d| d.sys_vendor = "DigitalOcean".into()), Some(Cloud::DigitalOcean)),
        (dmi(|d| d.sys_vendor = "Hetzner".into()), Some(Cloud::Hetzner)),
        (dmi(|d| d.sys_vendor = "Vultr".into()), Some(Cloud::Vultr)),
        (dmi(|d| d.sys_vendor = "UpCloud".into()), Some(Cloud::UpCloud)),
        (dmi(|d| d.sys_vendor = "Scaleway".into()), Some(Cloud::Scaleway)),
        (dmi(|d| d.sys_vendor = "Linode".into()), Some(Cloud::Akamai)),
        (dmi(|d| d.product_name = "Exoscale Compute Platform".into()), Some(Cloud::Exoscale)),
        (dmi(|d| d.product_name = "OpenStack Nova".into()), Some(Cloud::OpenStack)),
        (dmi(|d| (d.sys_vendor, d.product_name) = ("QEMU".into(), "Standard PC (Q35 + ICH9, 2009)".into())), None),
        (dmi(|d| (d.sys_vendor, d.product_name) = ("LENOVO".into(), "20XW0055US".into())), None),
        // A word inside another vendor name is no match of an exact row.
        (dmi(|d| d.sys_vendor = "Google LLC Labs".into()), None),
        (Dmi::default(), None),
    ];
    for (d, want) in cases {
        assert_eq!(d.cloud(), want, "{d:?}");
    }
    for r in TABLE {
        assert!(!r.source.is_empty() && !r.word.is_empty(), "{r:?}");
    }
}

/// The files of a directory of the test, trimmed; a missing file is empty.
#[test]
fn the_dmi_files_are_read_from_a_directory() {
    let dir = std::env::temp_dir().join(format!("pod-hostprobe-dmi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sys_vendor"), "Google\n").unwrap();
    std::fs::write(dir.join("product_name"), "Google Compute Engine\n").unwrap();
    let d = Dmi::read(&dir);
    assert_eq!(d.sys_vendor, "Google");
    assert_eq!(d.chassis_asset_tag, "");
    assert_eq!(cloud(&dir), Some(Cloud::Gcp));
    assert_eq!(cloud(&dir.join("absent")), None);
    std::fs::remove_dir_all(&dir).unwrap();
}
