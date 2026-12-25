//! One exported function for each crate of the Worker class
//! (`scripts/wasm-class.txt`, call C1684). Each function calls the crate as
//! a Worker does and returns 1 when the result is correct.
//! `scripts/check-wasm.sh` builds one module for each crate (its feature),
//! checks that the module imports nothing and stays under its budget, and
//! runs the function under wasmtime.

/// Mint and verify a token, and compute the MAC of the first vector of
/// `crates/pod-relay-core/vectors/tokens.json`. `now_ms` comes from the
/// caller, as the time of a Worker does.
#[cfg(feature = "pod-relay-core")]
#[unsafe(no_mangle)]
pub extern "C" fn probe_pod_relay_core(now_ms: u64) -> u32 {
    use pod_relay_core::token::{Scope, Secret, mac, mint, verify};
    let now_ms = plant::now_ms(now_ms);
    let Ok(vector) = Secret::new(b"test-mint-secret-0123456789abcdef") else {
        return 0;
    };
    const FIRST: &str = "1975cc64d7ab91d4190b25869c0b8b8ffe59e737f1303b24803a427635fcdad5";
    if mac(&vector, 1_767_225_600_000, Scope::Forward) != FIRST {
        return 0;
    }
    let Ok(secret) = Secret::new(&[7; 32]) else {
        return 0;
    };
    let Ok(token) = mint(&secret, Scope::Forward, now_ms, 60_000) else {
        return 0;
    };
    let taken = verify(std::slice::from_ref(&secret), Scope::Forward, &token, now_ms).is_ok();
    let other = verify(std::slice::from_ref(&secret), Scope::Iroh, &token, now_ms).is_err();
    u32::from(taken && other && middlewares(now_ms) && docs() && ssh(now_ms) && ssh_state(now_ms) && nets())
}

/// Read a list, judge two answers of `/health`, and give the order and the
/// DERP map, as a Worker does for one request.
#[cfg(feature = "pod-relay-core")]
fn middlewares(now_ms: u64) -> bool {
    use pod_relay_core::middleware::{Relay, Settings, Table, list, plan, probe, shape};
    const LIST: &str = r#"[{"name":"mw-a","host":"mw-a.ts.example","roads":["derp"]},
        {"name":"mw-b","host":"mw-b.ts.example","roads":["derp"]}]"#;
    let (Ok(list), settings) = (list(LIST), Settings::default()) else {
        return false;
    };
    let mut table = Table::default();
    let fast = probe(200, br#"{"ok":true,"roads":{"derp":true}}"#, 40, Relay::Ts, &settings);
    let off = probe(200, br#"{"ok":true,"roads":{"derp":false}}"#, 40, Relay::Ts, &settings);
    table.observe("mw-a", now_ms, fast, &settings);
    table.observe("mw-b", now_ms, off, &settings);
    let plan = plan(&list, &table, Relay::Ts, now_ms);
    let map = shape::derp_map(&plan, "probe", "the probe");
    let nodes = map["Regions"]["900"]["Nodes"].as_array().map_or(0, Vec::len);
    plan.preferred.len() == 1 && plan.left_out().count() == 1 && nodes == 1
}

/// Write the documents of a middleware of the iroh relay for the `Host` of
/// a request, as a Worker does for `/llms.txt`.
#[cfg(feature = "pod-relay-core")]
fn docs() -> bool {
    use pod_relay_core::contract::facts::Deployment;
    use pod_relay_core::docs::{self, Kind, Live};
    use pod_relay_core::middleware::{Middleware, Relay};
    let mw = Middleware {
        name: "mw-a".into(),
        host: "mw-a.iroh.example".into(),
        region: None,
        colo: None,
        roads: vec!["iroh".into()],
        ipv4: None,
        ipv6: None,
    };
    let all = [Deployment {
        relay: Relay::Iroh,
        service: "probe".into(),
        origin: "iroh.example".into(),
        hosts: Vec::new(),
        middlewares: vec![mw],
        pin: None,
    }];
    let Some(site) = docs::site(&all, Some("MW-A.iroh.example:443")) else {
        return false;
    };
    let files = docs::files(&site, &Live::of(Kind::Middleware, Relay::Iroh));
    site.kind == Kind::Middleware
        && files.index.contains("`https://mw-a.iroh.example`, then `https://iroh.example`")
        && files.full.contains("wss://mw-a.iroh.example:443/relay")
}

/// Route a request of the ssh contract, read its target, judge its policy,
/// and count it in the brake and the slots, as the role does for one
/// connection.
#[cfg(feature = "pod-relay-core")]
fn ssh(now_ms: u64) -> bool {
    use pod_relay_core::ssh::brake::{Brake, Who};
    use pod_relay_core::ssh::slots::{Caps, Slots};
    use pod_relay_core::ssh::{asked, policy::Policy, routes, target};
    let Ok(Some(read)) = target::path_token("/t/ephm1.9.forward.ab/connect/github.com/22") else {
        return false;
    };
    let route = routes::classify("GET", &read.target, routes::Served::default()).map(|r| r.id);
    let Some(asked) = asked::asked(&read.target) else {
        return false;
    };
    let policy = Policy::default();
    let found = Policy::literal("140.82.112.3", asked.port).map(|at| vec![at]);
    let dialed = policy.checked("140.82.112.3", asked.port, None, found).is_ok();
    let bad = policy.bad_target("db.internal", 22).is_some();
    let brake = Brake::new(1, 60_000, 16, std::sync::Arc::new(move || now_ms));
    let who = Who::of(Some(core::net::IpAddr::from([192, 0, 2, 1])));
    let braked = brake.take(who).is_ok() && brake.take(who).is_err();
    let slots = Slots::new(Caps { per_address: 1, total: 0 });
    let held = slots.admit(core::net::IpAddr::from([192, 0, 2, 1]), now_ms);
    let refused = slots.admit(core::net::IpAddr::from([192, 0, 2, 1]), now_ms).is_err();
    route == Some(routes::Id::Connect) && dialed && bad && braked && held.is_ok() && refused
}

/// Check the signature of a net's index and decide its put, as a Worker does
/// for one request: a deletion of `vectors/net-index.json`, at its own time.
#[cfg(feature = "pod-relay-core")]
fn nets() -> bool {
    use pod_relay_core::ssh::nets::OwnerId;
    use pod_relay_core::ssh::nets::record::{Checked, Decided, Put, decide};
    const INDEX: &str = concat!(
        "podssh-net-index 1\n",
        "owner ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA11UHVOCACl0jfu9YJgNXZrmz5aFYaKlAqyiZWHiOOw\n",
        "serial 8\nissued 1793577600\ndeleted\n"
    );
    const SIGNATURE: &str = concat!(
        "U1NIU0lHAAAAAQAAADMAAAALc3NoLWVkMjU1MTkAAAAgDXVQdU4IAKXSN+71gmA1dmubPloVhoqUCrKJlYeI47AA",
        "AAAQcG9kc3NoLW5ldC1pbmRleAAAAAAAAAAGc2hhNTEyAAAAUwAAAAtzc2gtZWQyNTUxOQAAAECMR2sJkhBlT9Df",
        "v2NGPHPwBJHRJiqBAuuOAIPZ7bnQD8E7qdba4eo0G6b/MJclwp9L/Va10QyHKv4rDGvwRjYK"
    );
    let Some(owner) = OwnerId::parse("f190ae55192f7a34eeb31b72227d1c99d927a57db8c7765306f69c97070ef2d8") else {
        return false;
    };
    let put = Put { index: INDEX.into(), signature: SIGNATURE.into(), body: None };
    let changed = Put { index: INDEX.replace("serial 8", "serial 9"), ..put.clone() };
    let taken = Checked::of(put, &owner).and_then(|checked| decide(None, checked, 1_793_577_600_000));
    matches!(taken, Ok(Decided::Taken(_))) && Checked::of(changed, &owner).is_err()
}

/// Make a pair and find it by its tokens, meet two sides at a nameplate of
/// the mailbox, and take a token of one session once, as the role does for
/// one request; the randomness is the caller's, as a Worker's
/// `crypto.getRandomValues`.
#[cfg(feature = "pod-relay-core")]
fn ssh_state(now_ms: u64) -> bool {
    use pod_relay_core::ssh::mailbox::{APPID, Table};
    use pod_relay_core::ssh::once::Once;
    use pod_relay_core::ssh::pairs::{Pairs, Random, Role};
    let seed = std::sync::atomic::AtomicU8::new(1);
    let random: Random = std::sync::Arc::new(move |out: &mut [u8]| {
        out.iter_mut().for_each(|b| *b = seed.fetch_add(7, std::sync::atomic::Ordering::Relaxed));
        Ok(())
    });
    let pairs: Pairs = Pairs::new(random.clone());
    let Ok(made) = pairs.make(now_ms) else {
        return false;
    };
    let found = pairs.find(&made.name, Role::Connect, Some(&made.connect), now_ms).is_some();
    let refused = pairs.find(&made.name, Role::Connect, Some(&made.node), now_ms).is_none();
    let table = Table::new(random);
    let mut one = table.connection(std::sync::Arc::new(|_| true));
    let bind = serde_json::json!({ "type": "bind", "appid": APPID, "side": "aaaa" });
    table.handle(&mut one, &bind, now_ms);
    let allocated = table.handle(&mut one, &serde_json::json!({ "type": "allocate" }), now_ms);
    let once = Once::new([3; 32]);
    let (token, _) = once.mint(now_ms, [5; 16]);
    let taken = once.take(&token, now_ms) && !once.take(&token, now_ms);
    found && refused && allocated.get(1).is_some_and(|a| a["nameplate"] == "1") && taken
}

/// The planted defects. Each one is for wasm32 only: a host build of the
/// workspace with each feature links no symbol that the host does not have.
mod plant {
    #[cfg(all(feature = "plant-import", target_arch = "wasm32"))]
    #[link(wasm_import_module = "host")]
    unsafe extern "C" {
        fn host_now_ms() -> u64;
    }

    /// The time of the caller, or the time of a plant.
    #[allow(dead_code, reason = "a module with no feature of a crate has no caller")]
    pub fn now_ms(now_ms: u64) -> u64 {
        #[cfg(all(feature = "plant-import", target_arch = "wasm32"))]
        // SAFETY: the plant declares a function of the host with no
        // argument; the import check must refuse the module before a run.
        let now_ms = now_ms.max(unsafe { host_now_ms() });
        #[cfg(all(feature = "plant-clock", target_arch = "wasm32"))]
        let now_ms = now_ms.max(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        );
        now_ms
    }
}

#[cfg(test)]
mod tests {
    /// The probe gives 1 on the host too, so that a 0 under wasmtime is a
    /// fault of the target, not of the probe.
    #[cfg(feature = "pod-relay-core")]
    #[test]
    fn the_probe_of_pod_relay_core_returns_1() {
        assert_eq!(super::probe_pod_relay_core(1_767_225_600_000), 1);
        assert_eq!(super::probe_pod_relay_core(0), 1);
    }
}
