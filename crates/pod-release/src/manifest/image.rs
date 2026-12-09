//! The manifest of an image of podos: `IMAGE-ARCH-artifact.json` with
//! `"kind": "image"`. It names the OCI archive, the EROFS file and the ext4
//! file of the image in zstd, its package list, its BUILDINFO and the result
//! of each rung that checked it, and it gives the OCI reference and digest,
//! the trust of the image and its rungs.

use serde::Deserialize;

use super::{Linking, Manifest, Role};

/// Who may run the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// The image of a host that the owner controls (`podinit adopt`).
    TrustedHost,
    /// The image of a box that holds hostile code.
    UntrustedSandbox,
}

/// The OCI image of the files.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Oci {
    /// `sha256:` and 64 lowercase hex digits.
    pub manifest_digest: String,
    /// The registry name with its tag: `ghcr.io/podutils/podos/host:TAG`.
    pub reference: String,
}

/// The architectures of an image and of a set.
pub(super) const ARCHES: [&str; 2] = ["amd64", "arm64"];

/// `true` for a name of lowercase letters, digits, `-` and `_`.
pub(super) fn is_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
}

/// A list of names ([`is_name`], no name twice), not empty.
pub(super) fn names(what: &str, list: Option<&Vec<String>>) -> Result<(), String> {
    let list = list.filter(|l| !l.is_empty()).ok_or_else(|| format!("the manifest gives no {what}"))?;
    names_of(what, list)
}

/// A list of names ([`is_name`], no name twice).
pub(super) fn names_of(what: &str, list: &[String]) -> Result<(), String> {
    for (at, name) in list.iter().enumerate() {
        if !is_name(name) {
            return Err(format!("the {what} {name:?} is not a name of lowercase letters, digits, `-` and `_`"));
        }
        if list[..at].contains(name) {
            return Err(format!("the manifest names the {what} {name} twice"));
        }
    }
    Ok(())
}

impl Manifest {
    /// `true` when the manifest has a field of an image.
    pub(super) fn has_image_field(&self) -> bool {
        self.trust.is_some() || self.oci.is_some() || self.erofs_algorithms.is_some() || self.rungs.is_some()
    }

    /// `true` when the manifest has a field of a kernel or of a build.
    pub(super) fn has_kernel_or_build_field(&self) -> bool {
        self.version.is_some()
            || self.vcpus_max.is_some()
            || self.tuning.is_some()
            || self.uml.is_some()
            || self.host_notes.is_some()
            || self.upstream.is_some()
            || self.commit.is_some()
            || self.build_flags.is_some()
    }

    /// An image or a set: an architecture of podos, linking `none`, and no
    /// field of a kernel or of a build.
    pub(super) fn check_media(&self, of: &str) -> Result<(), String> {
        if !ARCHES.contains(&self.arch.as_str()) {
            return Err(format!("the arch {:?} of the {of} is not amd64 or arm64", self.arch));
        }
        if self.linking != Linking::None {
            return Err(format!("the linking of the {of} is {:?}, not none", self.linking));
        }
        if self.has_kernel_or_build_field() {
            return Err(format!("the manifest of the {of} has a field of a kernel or a build"));
        }
        Ok(())
    }

    /// An image: its trust, its OCI digest and reference, its EROFS
    /// algorithms, an image file, at most one file of each role but the
    /// rungs, and one file of a rung for each name of `rungs` and no other.
    pub(super) fn check_image(&self) -> Result<(), String> {
        self.check_media("image")?;
        if self.has_set_field() {
            return Err("the manifest of an image has a field of a set".into());
        }
        if self.trust.is_none() {
            return Err("the manifest of an image gives no trust".into());
        }
        let oci = self.oci.as_ref().ok_or("the manifest of an image gives no oci")?;
        let digest = oci.manifest_digest.strip_prefix("sha256:").unwrap_or("");
        if !crate::lower_hex(digest, 64..=64) {
            return Err(format!("the OCI digest {:?} is not sha256: and 64 lowercase hex digits", oci.manifest_digest));
        }
        if !oci.reference.contains('/') || oci.reference.chars().any(|c| c.is_control() || c == ' ') {
            return Err(format!("the OCI reference {:?} is not a registry name", oci.reference));
        }
        names("erofs algorithm", self.erofs_algorithms.as_ref())?;
        names("rung", self.rungs.as_ref())?;
        let once = [Role::OciArchive, Role::Erofs, Role::Ext4Zst, Role::Packages, Role::Buildinfo];
        for role in once {
            if self.of_role(role).count() > 1 {
                return Err(format!("the manifest of an image has more than one file of the role {role:?}"));
            }
        }
        if ![Role::OciArchive, Role::Erofs, Role::Ext4Zst].iter().any(|r| self.of_role(*r).count() == 1) {
            return Err("the manifest of an image names no image file".into());
        }
        self.check_rungs()
    }

    /// The files of the role `rung` are `TARGET-ARCH-RUNG.json` or `.txt`
    /// for the names of `rungs`, each name once.
    fn check_rungs(&self) -> Result<(), String> {
        let rungs = self.rungs.as_deref().unwrap_or_default();
        let head = format!("{}-{}-", self.target, self.arch);
        let mut seen = Vec::new();
        for entry in self.of_role(Role::Rung) {
            let name = entry.asset.strip_prefix(&head).unwrap_or("");
            let name = name.strip_suffix(".json").or_else(|| name.strip_suffix(".txt")).unwrap_or("");
            if !rungs.iter().any(|r| r == name) {
                return Err(format!("the rung file {} is not of a rung in `rungs`", entry.asset));
            }
            if seen.contains(&name) {
                return Err(format!("the manifest names two rung files of the rung {name}"));
            }
            seen.push(name);
        }
        if let Some(missing) = rungs.iter().find(|r| !seen.contains(&r.as_str())) {
            return Err(format!("the rung {missing} has no file of the role rung"));
        }
        Ok(())
    }
}
