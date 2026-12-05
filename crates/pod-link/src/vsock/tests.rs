use super::*;

#[test]
fn an_address_is_vsock_cid_port_in_decimal() {
    let good = [
        ("vsock://3:22", VsockAddr::new(3, 22)),
        ("vsock://1:1024", VsockAddr::new(LOCAL_CID, 1024)),
        ("vsock://2:0", VsockAddr::new(HOST_CID, 0)),
        ("vsock://4294967294:4294967294", VsockAddr::new(u32::MAX - 1, u32::MAX - 1)),
    ];
    for (text, want) in good {
        let got: VsockAddr = text.parse().unwrap_or_else(|f: Failure| panic!("{text}: {f}"));
        assert_eq!(got, want);
        assert_eq!(got.to_string(), text);
    }
    let bad = [
        ("", "give vsock://CID:PORT"),
        ("3:22", "give vsock://CID:PORT"),
        ("VSOCK://3:22", "give vsock://CID:PORT"),
        ("vsock://3", "give vsock://CID:PORT"),
        ("vsock://:22", "the CID is not"),
        ("vsock://+3:22", "the CID is not"),
        ("vsock://-1:22", "the CID is not"),
        ("vsock://0x3:22", "the CID is not"),
        ("vsock://4294967296:22", "the CID is not"),
        ("vsock://3:", "the port is not"),
        ("vsock://3:22/", "the port is not"),
        ("vsock://3:22:1", "the port is not"),
        ("vsock://3: 22", "the port is not"),
        ("vsock://4294967295:22", "the wildcard"),
        ("vsock://3:4294967295", "the wildcard"),
    ];
    for (text, why) in bad {
        let f = text.parse::<VsockAddr>().expect_err(text);
        assert_eq!(f.class, Class::Usage, "{text}");
        assert_eq!(f.stage, Stage::Connect, "{text}");
        assert!(f.text().contains(why), "{text}: {f}");
    }
}

#[cfg(not(target_os = "linux"))]
#[tokio::test]
async fn another_system_has_no_vsock() {
    let f = probe().expect_err("probe");
    assert_eq!(f.class, Class::Unsupported);
    let f = connect(VsockAddr::new(HOST_CID, 22), Duration::from_secs(1)).await.err().expect("connect");
    assert_eq!(f.class, Class::Unsupported);
}

#[cfg(target_os = "linux")]
mod on_linux;
