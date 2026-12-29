//! The static probes of `pod-cover`, `pod-shape`, `pod-harness`,
//! `pod-sidecar`, `pod-offline`, `pod-gzip`, `pod-gotmpl`, `pod-trial`,
//! `pod-portal` and `pod-dial`.

/// pod-cover: the switch, the proof length and the mux link in.
pub fn cover() -> String {
    let switch = pod_cover::Switch::new([7u8; 32]).bind(&[2u8; 32]);
    let proof = switch.prove([1u8; 16], 1_700_000_000);
    format!("pod-cover: {} bytes in a switch proof", proof.len())
}

/// pod-shape: the built-in traffic profiles and the shaper link in.
pub fn shape() -> String {
    let profile = pod_shape::Profile::load("page-load").expect("page-load profile");
    let mut shaper = pod_shape::Shaper::new(profile, 7);
    let shaped = shaper.shape(5);
    format!("pod-shape: {} profiles, shaped {} bytes", pod_shape::NAMES.len(), shaped.body)
}

/// pod-harness: the claim checker and the budget link in.
pub fn harness() -> String {
    let findings = pod_harness::check_claims("No claim here.");
    format!("pod-harness: {} findings, budget {} s", findings.len(), pod_harness::BUDGET_SECS)
}

/// pod-sidecar: the simulator and the disagreement probe link in.
pub fn sidecar() -> String {
    let mut silent = pod_sidecar::probe::Silent;
    let finding = pod_sidecar::Probe::run(&mut silent);
    let raw = pod_sidecar::probe::raw_capability().map_or_else(|r| r.reason().to_string(), |()| "available".into());
    format!("pod-sidecar: enabled {}, silent probe {}, raw {raw}", pod_sidecar::ENABLED, finding.verdict)
}

/// pod-offline: the serial address parser and the KISS frame codec link in.
pub fn offline() -> String {
    let spec = pod_offline::serial::SerialSpec::parse("serial:/dev/ttyUSB0,115200").expect("a serial spec");
    let frame = pod_offline::serial::kiss::encode(pod_offline::serial::kiss::PORT_AX25, b"probe").expect("KISS");
    format!("pod-offline: {}, {} bytes in a KISS frame", spec.address(), frame.len())
}

/// pod-natprobe: the sans-IO probe machine, simulator and JSON report link in.
pub fn natprobe() -> String {
    let pp: std::net::SocketAddr = "203.0.113.1:3478".parse().expect("pp");
    let aa: std::net::SocketAddr = "203.0.113.2:3479".parse().expect("aa");
    let mut world = pod_natprobe::sim::SimWorld::new(
        std::net::Ipv4Addr::new(192, 168, 1, 10),
        vec![pod_natprobe::sim::NatSpec::home_eim_apdf(std::net::IpAddr::V4(std::net::Ipv4Addr::new(
            198, 51, 100, 10,
        )))],
        vec![pod_natprobe::sim::SimStunServer::rfc5780("s1", pp, aa)],
        1,
    );
    let mut cfg = pod_natprobe::Settings::for_profile(
        pod_natprobe::Profile::Fast,
        vec![pod_natprobe::ServerEndpoint::new("s1", pp)],
    )
    .with_addr_policy(pod_natprobe::wire::AddrPolicy::Lab);
    cfg.run_nat64 = false;
    cfg.run_portmap = false;
    cfg.run_ipv6 = false;
    let (rep, _) = pod_natprobe::sim::drive_sim(cfg, &mut world, 1).expect("sim");
    let _ = pod_natprobe::Prober::new();
    let json_len = rep.to_json().map_or(0, |j| j.len());
    format!("pod-natprobe: {}, {} bytes JSON", rep, json_len)
}

/// pod-gzip: the members of a short stream, so that the pool and the
/// encoder link in.
pub fn gzip() -> String {
    use std::io::Write;
    let mut w = pod_gzip::Members::new(Vec::new(), pod_gzip::host_threads());
    let out = w.write_all(b"static-probe").and_then(|()| w.finish());
    format!("pod-gzip: {}", out.map_or_else(|e| e.to_string(), |o| format!("{} bytes", o.len())))
}

/// pod-gotmpl: a template of docker's `--format` against one row.
pub fn gotmpl() -> String {
    let row = pod_gotmpl::Data::text(&[("Names", "static-probe".to_string())]);
    let text = pod_gotmpl::render_with_documents("{{.Names | upper}}", &[("Names", "static-probe".to_string())], &[]);
    let list = pod_gotmpl::Template::parse("{{len .Names}}").and_then(|t| t.render_list(&[row], &[]));
    format!(
        "pod-gotmpl: {} {}",
        text.unwrap_or_else(|e| e.to_string()),
        list.unwrap_or_else(|e| e.to_string()).trim_end()
    )
}

/// pod-trial: the validator refuses an empty directory of evidence.
pub fn trial() -> String {
    let manifest = br#"{"schema":"pod-trial.manifest.v1","name":"probe","runs":1,"timeout_ms":1,"work":"ops",
        "cases":[{"id":"a","argv":["true"]}]}"#;
    let got = pod_trial::check(manifest, &Default::default());
    format!("pod-trial: {}", got.map_or_else(|e| e.to_string(), |c| format!("{} cells", c.len())))
}

/// pod-portal: a server with one target, whose state is read before it
/// listens.
pub fn portal() -> String {
    let token = pod_portal::Token::new("Authorization", pod_portal::Form::Text, "a-made-up-token-of-a-probe");
    let target = pod_portal::Target::parse("probe=127.0.0.1:9", false);
    let status = token.and_then(|token| {
        let settings = pod_portal::Settings::new(token, vec![target?]);
        let portal = pod_portal::Portal::new(settings, std::sync::Arc::new(|_: &pod_portal::Note| {}));
        portal.map(|portal| portal.status()).map_err(|e| e.chain())
    });
    format!("pod-portal: {}", status.map_or_else(|e| e, |s| format!("{} of {} open", s.open, s.limit)))
}

/// pod-dial: a config and a target of it, whose dial starts and is given up.
pub fn dial(way: std::sync::Arc<dyn pod_core::Dial>) -> String {
    let provider = std::sync::Arc::new(pod_tls::crypto::provider());
    let tls = pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("static-probe")));
    let way = pod_ws::Way::new(std::sync::Arc::new(tls), way, "static-probe");
    let route = pod_dial::Route::new(way, pod_tls::Trust::Default);
    let config = pod_dial::Config::parse(br#"{"url": "ws://127.0.0.1:9/ws"}"#, std::path::Path::new("/"));
    let target = config.and_then(|config| pod_dial::Target::new(std::sync::Arc::new(config), "probe", route));
    let open = async {
        let target = target?;
        let held = target.hold();
        let open = tokio::time::timeout(std::time::Duration::ZERO, target.open()).await;
        drop(held);
        Ok::<_, pod_dial::Error>(open.is_err())
    };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    let given_up = runtime.block_on(open);
    format!("pod-dial: {}", given_up.map_or_else(|e| e.to_string(), |up| format!("the dial was given up: {up}")))
}
/// pod-alloc: the allocator of the probe says its level; another one than the
/// one that ships ends the probe.
pub fn alloc() -> String {
    let level = pod_alloc::secure_level();
    assert_eq!(level, pod_alloc::SHIPS, "the allocator of the probe");
    format!("pod-alloc: {}, secure level {level:?}", pod_alloc::NAME)
}
