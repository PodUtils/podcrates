//! The row `netns wire` ([`pod_hostprobe::probes::NETNS_WIRE`]) on this host,
//! as the caller and, for root, again as uid and gid 65534 with no
//! capabilities. The row gives the wire (`tun` or `veth`) or a denial with
//! the errno of each wire. A skip names the namespace that was not made.
//! With no libtest (`harness = false`): the binary reads the flag of a probe
//! child first, and has one thread.

#[cfg(target_os = "linux")]
fn main() {
    use pod_hostprobe::probes::NETNS_WIRE;
    use pod_hostprobe::verdict::Verdict;
    use pod_hostprobe::{Settings, child::Spawner, run_child};
    use pod_testkit::host::skip_line;
    use pod_testkit::nobody;

    let settings = Settings::default();
    let args: Vec<String> = std::env::args().collect();
    if args.get(1) == Some(&settings.child_flag) {
        let name = args.get(2).map_or("", String::as_str);
        std::process::exit(run_child(name, &mut std::io::stdout()));
    }
    let spawner = Spawner::new(&settings);
    let row = spawner.run_probe(NETNS_WIRE, 0);
    println!("netns_wire: {} [{}]", row.row(NETNS_WIRE), row.reason);
    match row.verdict {
        Verdict::Ok => assert!(matches!(row.value("wire"), Some("tun" | "veth")), "{}", row.row(NETNS_WIRE)),
        Verdict::Denied => {
            assert_eq!(row.value("wire"), Some("none"), "{}", row.row(NETNS_WIRE));
            assert!(row.errno.is_some(), "a denial has an errno");
        }
        Verdict::Skip => skip_line(&row.row(NETNS_WIRE)),
    }
    if nobody::is_root() {
        match nobody::again(&[], &[]) {
            Ok(code) => std::process::exit(code),
            Err(why) => skip_line(&why),
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}
