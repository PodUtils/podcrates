//! The manifest of a set of podos: `set-ARCH-artifact.json` with
//! `"kind": "set"`. It names the kernels and the ext4 and EROFS images of
//! one architecture, and gives each pair `(profile, rung, kernel, format,
//! init)` that the release checked, with its status, its proof and the
//! command line of the kernel. The files of the set have one digest
//! ([`set_digest`]): the caller pins it ([`Manifest::set_pinned`]), and the
//! check of the manifest computes it again and refuses another value.
//!
//! A kernel of the table that is no file of the set has no qualified pair.
//! The digest covers the files of the set, not the pairs: the pin of the
//! manifest (its line in the signed `SHA256SUMS`) covers the pairs.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::image::{is_name, names_of};
use super::{Entry, Manifest, Role, Trust};
use crate::{Error, hex};

/// The root file system format of a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub enum Format {
    #[serde(rename = "erofs")]
    Erofs,
    #[serde(rename = "ext4.zst")]
    Ext4Zst,
}

impl Format {
    /// The role of the image file of this format.
    pub fn role(self) -> Role {
        match self {
            Format::Erofs => Role::Erofs,
            Format::Ext4Zst => Role::Ext4Zst,
        }
    }
}

/// What the release found about a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A check of the release booted or mounted the pair.
    Qualified,
    /// No check of the release covers the pair.
    Unqualified,
    /// The kernel cannot read the image.
    Incompatible,
}

/// One kernel file of the set.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct KernelInfo {
    /// The EROFS decompressors that the kernel has.
    pub erofs_decoders: Vec<String>,
    /// How a guest reads the config of the kernel: `proc`.
    pub ikconfig: String,
    /// The name of the kernel in a pair: `native-arm64`.
    pub target: String,
}

/// Whether the kernel reads the EROFS file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ErofsFit {
    /// The algorithms of the file.
    pub algorithms: Vec<String>,
    /// `true` when `missing` is empty.
    pub compatible: bool,
    /// The decompressors of the kernel.
    pub decoders: Vec<String>,
    /// The algorithms of the file that the kernel lacks.
    pub missing: Vec<String>,
}

/// One pair of a kernel and an image.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Tuple {
    pub profile: String,
    pub rung: String,
    /// The `target` of a [`KernelInfo`].
    pub kernel: String,
    pub format: Format,
    /// Who runs as init: `image` or `podvm`.
    pub init: String,
    pub console: String,
    pub trust: Trust,
    pub status: Status,
    /// How the release proved the pair: `boot` or `erofs-mount`.
    #[serde(default)]
    pub proof: Option<String>,
    /// The release asset of the result of the check.
    #[serde(default)]
    pub evidence: Option<String>,
    /// The command line of the kernel.
    #[serde(default)]
    pub cmdline: Option<String>,
    #[serde(default)]
    pub kernel_asset: Option<String>,
    #[serde(default)]
    pub image_asset: Option<String>,
    /// Why the pair is not qualified.
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub erofs: Option<ErofsFit>,
}

/// The digest of the files of a set: the SHA-256 of the canonical JSON
/// (keys in order, no space) of the list of `{"asset","sha256"}` of the
/// files, sorted by asset. The digest of podos is the same value.
pub fn set_digest(files: &[Entry]) -> String {
    let mut files: Vec<&Entry> = files.iter().collect();
    files.sort_by(|a, b| a.asset.cmp(&b.asset));
    let list: Vec<String> = files
        .iter()
        .map(|e| {
            let asset = serde_json::to_string(&e.asset).unwrap_or_default();
            format!("{{\"asset\":{asset},\"sha256\":\"{}\"}}", e.sha256)
        })
        .collect();
    hex(&crate::sha256(format!("[{}]", list.join(",")).as_bytes()))
}

impl Manifest {
    /// `true` when the manifest has a field of a set.
    pub(super) fn has_set_field(&self) -> bool {
        self.kernels.is_some() || self.set_digest.is_some() || self.tuples.is_some()
    }

    /// A set: the target `set-ARCH`, a digest that agrees with its files,
    /// the kernel files with their table, and the rules of each pair
    /// ([`Manifest::check_tuple`]), no pair twice.
    pub(super) fn check_set(&self) -> Result<(), String> {
        self.check_media("set")?;
        if self.has_image_field() {
            return Err("the manifest of a set has a field of an image".into());
        }
        if self.target != format!("set-{}", self.arch) {
            return Err(format!("the target {:?} of a set is not set-{}", self.target, self.arch));
        }
        let declared = self.set_digest.as_deref().unwrap_or("");
        if !crate::lower_hex(declared, 64..=64) {
            return Err("the set_digest is not 64 lowercase hex digits".into());
        }
        let digest = set_digest(&self.files);
        if declared != digest {
            return Err(format!("the set_digest is {declared}, but the files of the set have {digest}"));
        }
        let kernels = self.kernels.as_ref().filter(|k| !k.is_empty()).ok_or("the manifest of a set has no kernels")?;
        for (asset, info) in kernels {
            if self.file(asset).is_some_and(|e| e.role != Role::Kernel) {
                return Err(format!("the kernel {asset} is not a file of the role kernel"));
            }
            names_of("erofs decoder", &info.erofs_decoders)?;
            if !is_name(&info.ikconfig) || !is_name(&info.target) {
                return Err(format!("the ikconfig or the target of the kernel {asset} is not a name"));
            }
        }
        if let Some(e) = self.of_role(Role::Kernel).find(|e| !kernels.contains_key(&e.asset)) {
            return Err(format!("the kernel file {} is not in `kernels`", e.asset));
        }
        let tuples = self.tuples.as_deref().filter(|t| !t.is_empty()).ok_or("the manifest of a set has no tuples")?;
        for (at, tuple) in tuples.iter().enumerate() {
            self.check_tuple(tuple, kernels)?;
            let same = |o: &Tuple| (&o.profile, &o.rung, &o.kernel, o.format, &o.init) == key(tuple);
            if tuples[..at].iter().any(same) {
                return Err(format!("the set names the pair {} twice", shown(tuple)));
            }
        }
        Ok(())
    }

    /// One pair: names, a kernel of the table, and by its status:
    /// `qualified` has the proof, the evidence, the command line and the
    /// assets of the kernel and of the image (the roles of its format), and
    /// an EROFS pair that the kernel reads; another status has a reason, and
    /// no proof, evidence or command line; `incompatible` has an EROFS pair
    /// that the kernel cannot read.
    fn check_tuple(&self, t: &Tuple, kernels: &BTreeMap<String, KernelInfo>) -> Result<(), String> {
        let at = shown(t);
        let names = [&t.profile, &t.rung, &t.kernel, &t.init];
        if names.iter().any(|n| !is_name(n)) || !plain_console(&t.console) {
            return Err(format!("the pair {at} has a field that is not a name"));
        }
        if !kernels.values().any(|k| k.target == t.kernel) {
            return Err(format!("the kernel of the pair {at} is not in `kernels`"));
        }
        if let Some(fit) = &t.erofs {
            if fit.compatible != fit.missing.is_empty() {
                return Err(format!("the erofs fit of the pair {at} has `compatible` that disagrees with `missing`"));
            }
        }
        let fits = t.erofs.as_ref().map(|f| f.compatible);
        match t.status {
            Status::Qualified => {
                let (Some(proof), Some(evidence), Some(cmdline), Some(kernel), Some(image)) =
                    (&t.proof, &t.evidence, &t.cmdline, &t.kernel_asset, &t.image_asset)
                else {
                    return Err(format!("the qualified pair {at} lacks proof, evidence, cmdline or an asset"));
                };
                if t.reason.is_some() || !is_name(proof) || !crate::index::plain_name(evidence) || cmdline.is_empty() {
                    return Err(format!("the qualified pair {at} has a bad proof, evidence, cmdline or reason"));
                }
                if cmdline.chars().any(char::is_control) {
                    return Err(format!("the cmdline of the pair {at} has a control character"));
                }
                if kernels.get(kernel).is_none_or(|k| k.target != t.kernel) || self.file(kernel).is_none() {
                    return Err(format!("the kernel asset {kernel} of the pair {at} is not the kernel {}", t.kernel));
                }
                if self.file(image).is_none_or(|e| e.role != t.format.role()) {
                    return Err(format!(
                        "the image asset {image} of the pair {at} is not a file of the role of its format"
                    ));
                }
                if t.format == Format::Erofs && fits != Some(true) {
                    return Err(format!("the qualified pair {at} has an EROFS file that the kernel cannot read"));
                }
            }
            Status::Unqualified | Status::Incompatible => {
                if t.reason.as_deref().is_none_or(|r| r.is_empty() || r.chars().any(char::is_control)) {
                    return Err(format!("the pair {at} is not qualified and gives no reason"));
                }
                if t.proof.is_some() || t.evidence.is_some() || t.cmdline.is_some() {
                    return Err(format!("the pair {at} is not qualified, but it has a proof, evidence or cmdline"));
                }
                if (t.status == Status::Incompatible) != (fits == Some(false)) {
                    return Err(format!("the status of the pair {at} does not agree with its erofs fit"));
                }
            }
        }
        Ok(())
    }

    /// The pairs of a set that the release qualified.
    pub fn qualified(&self) -> impl Iterator<Item = &Tuple> {
        self.tuples.iter().flatten().filter(|t| t.status == Status::Qualified)
    }

    /// The pairs of a set for `profile` and `rung`, in the order of the
    /// manifest, with every status.
    pub fn pairs<'a>(&'a self, profile: &'a str, rung: &'a str) -> impl Iterator<Item = &'a Tuple> {
        self.tuples.iter().flatten().filter(move |t| t.profile == profile && t.rung == rung)
    }

    /// The digest of the files of a set, when it is the digest that the
    /// caller pinned (64 lowercase hex digits).
    pub fn set_pinned(&self, pin: &str) -> Result<&str, Error> {
        let got = self.set_digest.as_deref().filter(|_| self.kind() == super::Kind::Set);
        match got {
            Some(got) if got == pin => Ok(got),
            Some(got) => Err(Error::Refused(format!("the set_digest is {got}, not the pinned {pin}"))),
            None => Err(Error::Refused("the manifest is not a set".into())),
        }
    }

    /// The set agrees with `image`, the manifest of an image of the same
    /// release and architecture: for each pair of its profile (the target
    /// of the image) that the set qualified, the image file has the size
    /// and the SHA-256 of the set, the trust is the trust of the image, and
    /// the evidence is a rung file of the image.
    pub fn agrees_with(&self, image: &Manifest) -> Result<(), String> {
        if self.kind() != super::Kind::Set || image.kind() != super::Kind::Image {
            return Err("agrees_with takes a set and an image".into());
        }
        if (&self.release, &self.arch) != (&image.release, &image.arch) {
            return Err(format!("the image {} is of another release or arch than the set", image.target));
        }
        for t in self.qualified().filter(|t| t.profile == image.target) {
            let (Some(asset), Some(evidence)) = (&t.image_asset, &t.evidence) else { continue };
            let (Some(own), Some(theirs)) = (self.file(asset), image.file(asset)) else {
                return Err(format!("the image {} has no file {asset} of the pair {}", image.target, shown(t)));
            };
            if (own.size, &own.sha256) != (theirs.size, &theirs.sha256) {
                return Err(format!("the file {asset} of the set is not the file of the image {}", image.target));
            }
            if image.trust != Some(t.trust) {
                return Err(format!("the trust of the pair {} is not the trust of the image", shown(t)));
            }
            if image.file(evidence).is_none_or(|e| e.role != Role::Rung) {
                return Err(format!("the evidence {evidence} of the pair {} is no rung file of the image", shown(t)));
            }
        }
        Ok(())
    }
}

/// The key of a pair.
fn key(t: &Tuple) -> (&String, &String, &String, Format, &String) {
    (&t.profile, &t.rung, &t.kernel, t.format, &t.init)
}

/// The pair in a message.
fn shown(t: &Tuple) -> String {
    format!("{}/{}/{}/{:?}", t.profile, t.rung, t.kernel, t.format)
}

/// A console name: `ttyS0`, `ttyAMA0`, `con0`.
fn plain_console(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric())
}
