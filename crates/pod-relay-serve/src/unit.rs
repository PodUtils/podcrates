//! The unit of systemd of the daemon (`podrelay print-unit`): a service of
//! the system with an account of its own (`DynamicUser=yes`), its state in
//! `/var/lib/podrelay`, the hardening of `pod-unit`, the one capability
//! that binds ports under 1024, and `MemoryMax=` over the ceiling that the
//! daemon keeps itself. Each secret file is a credential that systemd
//! copies for the program alone; no secret and no path of a secret is in
//! `ExecStart`.

use std::path::PathBuf;

use pod_core::Failure;
use pod_unit::Unit;

/// The name of the unit and of its state directory.
pub const NAME: &str = "podrelay";
/// The state directory of the unit: the ACME cache and the copy of the
/// DERP keys.
pub const STATE: &str = "/var/lib/podrelay";
/// The first line of the unit.
pub const MARK: &str = "podrelay print-unit (PodUtils/podcrates)";

/// One secret file of the daemon: its name as a credential, its file on the
/// host, and the variable that gives the daemon the path of its copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretFile {
    pub name: String,
    pub path: PathBuf,
    pub variable: String,
}

/// What the unit runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The binary, by its absolute path.
    pub program: PathBuf,
    /// The words after the program: `serve` and its flags, with no secret.
    pub args: Vec<String>,
    pub secrets: Vec<SecretFile>,
    /// The memory ceiling of the daemon, in bytes: `MemoryMax=` is a quarter
    /// over it, so that the daemon refuses sessions before the kernel stops
    /// it.
    pub ceiling: Option<u64>,
    /// The paths that the daemon writes outside its state directory.
    pub write: Vec<PathBuf>,
}

/// The unit of `plan`.
pub fn unit(plan: &Plan) -> Result<Unit, Failure> {
    let mut unit = Unit::new(NAME, &plan.program, MARK).system(None).args(&plan.args);
    unit.description = "podrelay: the DERP and iroh relays of a middleware".to_string();
    unit.state_dir = Some(NAME.to_string());
    for secret in &plan.secrets {
        unit = unit.secret_file(&secret.name, &secret.path, &secret.variable);
    }
    unit.hardening.write.extend(plan.write.iter().cloned());
    unit.hardening.capability("CAP_NET_BIND_SERVICE", "the daemon binds the ports 80 and 443 as no root")?;
    if let Some(ceiling) = plan.ceiling {
        let max = ceiling.saturating_add(ceiling / 4) >> 20;
        unit.hardening.add("MemoryMax", &format!("{max}M"))?;
    }
    Ok(unit)
}

/// The text of the unit of `plan`.
pub fn render(plan: &Plan) -> Result<String, Failure> {
    pod_unit::systemd::render(&unit(plan)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Plan {
        Plan {
            program: PathBuf::from("/usr/local/bin/podrelay"),
            args: vec!["serve".into(), "--name".into(), "mw-1.ts.example".into()],
            secrets: vec![SecretFile {
                name: "iroh-secret".into(),
                path: PathBuf::from("/etc/podrelay/iroh-secret"),
                variable: "PODRELAY_IROH_SECRET_FILE".into(),
            }],
            ceiling: Some(640 << 20),
            write: Vec::new(),
        }
    }

    #[test]
    fn the_unit_keeps_each_secret_as_a_credential_and_out_of_exec_start() {
        let text = render(&plan()).unwrap();
        for want in [
            "DynamicUser=yes",
            "LoadCredential=iroh-secret:/etc/podrelay/iroh-secret",
            "Environment=\"PODRELAY_IROH_SECRET_FILE=/run/credentials/podrelay.service/iroh-secret\"",
            "ExecStart=/usr/local/bin/podrelay serve --name mw-1.ts.example",
            "StateDirectory=podrelay",
            "CapabilityBoundingSet=CAP_NET_BIND_SERVICE",
            "AmbientCapabilities=CAP_NET_BIND_SERVICE",
            "MemoryMax=800M",
        ] {
            assert!(text.lines().any(|l| l == want), "{want}:\n{text}");
        }
        let exec = text.lines().find(|l| l.starts_with("ExecStart=")).unwrap();
        assert!(!exec.contains("secret"), "{exec}");
        assert!(pod_unit::systemd::audit(&text, true).is_empty());
    }
}
