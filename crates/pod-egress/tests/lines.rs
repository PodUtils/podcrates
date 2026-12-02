//! The line of each road that a dial did not open says the words of the
//! system alone: no line has the " (os error N)" of Rust
//! (PodUtils/podssh#368, ask 1).

use pod_egress::forwarder::ForwarderError;
use pod_egress::shadowsocks::OpenError;
use pod_egress::trojan::TrojanError;
use pod_egress::vless::VlessError;
use pod_egress::vmess::VmessError;
use pod_egress::wstunnel::WstunnelError;
use pod_proxy::DialError;
use pod_ws::ConnectError;

/// The proxy that a dial could not reach, as `pod-proxy` says it.
fn unreachable() -> DialError {
    let detail = "could not connect to 127.0.0.1:1: Connection refused (os error 111)".to_string();
    DialError::ProxyUnreachable { proxy: "127.0.0.1:1".into(), detail }
}

#[test]
fn no_line_of_a_road_has_the_code_of_rust() {
    let lines = [
        ForwarderError::Connect(ConnectError::Dial(unreachable())).line("wss://f.example/"),
        WstunnelError::Connect(ConnectError::Dial(unreachable())).line("wss://w.example"),
        VmessError::Dial(unreachable()).line("m.example:443", "h:22"),
        VlessError::Dial(unreachable()).line("l.example:443", "h:22"),
        TrojanError::Dial(unreachable()).line("t.example:443", "h:22"),
        OpenError::Dial(unreachable()).line("s.example:8388", "h:22"),
    ];
    for line in lines {
        assert!(line.ends_with("could not reach the proxy 127.0.0.1:1: Connection refused"), "{line}");
    }
    let answer = ForwarderError::Answer("sending the target failed: Broken pipe (os error 32)".into());
    assert_eq!(answer.line("f"), "the forwarder f: sending the target failed: Broken pipe");
}
