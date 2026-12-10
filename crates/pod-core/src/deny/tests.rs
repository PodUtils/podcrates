use super::*;

#[test]
fn a_net_clears_its_host_bits_and_holds_its_range() {
    let net = Net::parse("10.1.2.3/8").unwrap();
    assert!(net.contains("10.200.0.1".parse().unwrap()) && !net.contains("11.0.0.1".parse().unwrap()));
    assert!(Net::parse("0.0.0.0/0").unwrap().contains("8.8.8.8".parse().unwrap()));
    assert!(!Net::parse("::/0").unwrap().contains("8.8.8.8".parse().unwrap()));
    for bad in ["10.0.0.0/33", "::/129", "x/8", "10.0.0.0/", "10.0.0.0/+8", "10.0.0.0/-1"] {
        assert!(Net::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn an_ipv4_address_inside_an_ipv6_address_is_checked_as_ipv4() {
    let fixed = DenyList::fixed();
    for ip in ["::ffff:169.254.169.254", "::169.254.169.254", "64:ff9b::a9fe:a9fe", "2002:a9fe:a9fe::1"] {
        assert_eq!(fixed.check_ip(ip.parse().unwrap()), Some("fixed:metadata"), "{ip}");
    }
    assert_eq!(fixed.check_ip("64:ff9b::808:808".parse().unwrap()), None);
}

#[test]
fn a_host_is_made_lower_case_with_no_last_dot() {
    assert_eq!(parse_host("API.Example.COM."), Ok(Host::Name("api.example.com".into())));
    assert_eq!(parse_host("10.1.2.3"), Ok(Host::Ip("10.1.2.3".parse().unwrap())));
    assert_eq!(parse_host("[::1]"), Ok(Host::Ip("::1".parse().unwrap())));
    for bad in ["", "a..b", ".a", "a b", "[::1", "[fe80::1%25eth0]", "::1", "a@b", "a%2eb", "é.example"] {
        assert!(parse_host(bad).is_err(), "{bad}");
    }
}

/// The deny file is read with one open that does not wait: a FIFO with no
/// writer at its path is refused at once, and a file is read.
#[cfg(unix)]
#[test]
fn a_fifo_at_the_deny_file_is_refused_at_once() {
    let dir = crate::files::new_temp_dir(&std::env::temp_dir(), "pod-core-deny").unwrap();
    let fifo = dir.join("deny");
    pod_testkit::fifo::make(&fifo);
    let at = fifo.clone();
    let e = pod_testkit::fifo::within(&fifo, move || DenyList::read(&at).map(drop)).unwrap_err();
    assert_eq!(e.class, Class::Usage, "{}", e.chain());
    assert!(e.chain().contains("not a regular file"), "{}", e.chain());
    let file = dir.join("list");
    std::fs::write(&file, "10.0.0.0/8 # a net\n").unwrap();
    assert_eq!(DenyList::read(&file).unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}
