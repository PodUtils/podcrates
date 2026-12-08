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
    u32::from(taken && other)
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
