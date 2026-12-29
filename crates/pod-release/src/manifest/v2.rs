//! Fields of the second podos artifact schema.

use super::{Declared, Kind, Manifest, Role, SCHEMA, SCHEMA_V2};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootRequirements {
    pub cpu_isa_level: String,
    pub modes: Vec<BootMode>,
    pub static_release_compliant: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootMode {
    pub mode: String,
    pub cmdline: Vec<String>,
    pub cpu_flags: Vec<String>,
    pub gvisor: Option<bool>,
    pub host_tasks: Option<String>,
    pub isolation_grade: String,
    pub log_line: Option<String>,
    pub memory_file: Option<String>,
    pub ncpus_max: u32,
    pub ncpus_verified: Vec<u32>,
    pub needs: Vec<String>,
    pub trust_note: Option<String>,
    pub virtio: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ext4 {
    pub label: String,
    pub mtime: u64,
    pub sha256: String,
    pub size: u64,
    pub unpack: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub address_bits: u32,
    pub asset: String,
    pub cpus_max: u32,
    pub memory_mib_max: Option<u64>,
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

/// A version 2 field, when present, must have its declared type.
pub(super) fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

impl Manifest {
    pub(super) fn check_version(&self) -> Result<(), String> {
        let wasm = self.abilities.is_some()
            || self.engine.is_some()
            || self.host_abi.is_some()
            || self.linux.is_some()
            || self.variants.is_some();
        match self.schema.as_str() {
            SCHEMA => {
                if let Some(kind) = self.kind
                    && !matches!(kind, Declared::Image | Declared::Set)
                {
                    let name = format!("{kind:?}").to_lowercase();
                    return Err(format!("unknown variant `{name}` in {SCHEMA}"));
                }
                if wasm
                    || self.boot_requirements.is_some()
                    || self.ext4.is_some()
                    || self
                        .files
                        .iter()
                        .any(|e| matches!(e.role, Role::ModulesBuiltin | Role::ErofsKwroot | Role::KwrootDescriptor))
                {
                    return Err(format!("unexpected version 2 field or role in {SCHEMA}"));
                }
            }
            SCHEMA_V2 => {
                if self.version.is_some() != (self.kind() == Kind::Build)
                    || self.kind.is_none()
                    || self.uml.is_some()
                    || self.host_notes.is_some()
                    || self.vcpus_max.is_some() && self.kind() != Kind::WasmBundle
                {
                    return Err("invalid kind or kernel fields for version 2".into());
                }
                if wasm != (self.kind() == Kind::WasmBundle)
                    || self.ext4.is_some() != (self.kind() == Kind::Image)
                    || self.boot_requirements.is_some() != (self.kind() == Kind::Kernel)
                {
                    return Err("the manifest fields do not match the declared kind".into());
                }
                if let Some(boot) = &self.boot_requirements
                    && (boot.modes.is_empty() || boot.modes.iter().any(|m| m.ncpus_max == 0))
                {
                    return Err("the boot requirements give no CPU".into());
                }
            }
            other => return Err(format!("unknown manifest schema {other:?}")),
        }
        Ok(())
    }

    pub(super) fn check_wasm(&self) -> Result<(), String> {
        if self.tuning.is_some()
            || self.upstream.is_some()
            || self.commit.is_some()
            || self.build_flags.is_some()
            || self.has_set_field()
            || self.has_image_field()
        {
            return Err("the Wasm bundle has a field of another kind".into());
        }
        if self.abilities.is_none()
            || self.host_abi.is_none()
            || self.engine.is_none()
            || self.linux.is_none()
            || self.vcpus_max.unwrap_or(0) == 0
        {
            return Err("the Wasm bundle lacks engine or ABI information".into());
        }
        let variants = self.variants.as_ref().filter(|v| !v.is_empty()).ok_or("the Wasm bundle has no variants")?;
        for v in variants {
            if !self.file(&v.asset).is_some_and(|e| {
                matches!(e.role, Role::Kernel | Role::KernelWasm64) && e.size == v.size && e.sha256 == v.sha256
            }) {
                return Err(format!("the Wasm variant {} disagrees with its file", v.name));
            }
        }
        Ok(())
    }
}
