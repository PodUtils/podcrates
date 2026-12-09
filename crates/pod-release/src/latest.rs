//! The latest release of a product that signs on a branch, as a pin
//! (feature `fetch`; PodUtils/podcrates#308, requirement 1). podos
//! publishes no pointer file of its own: the pointer is its
//! `release-index.json` at the fixed URL `releases/latest/download/` of
//! GitHub ([`Source::latest_file`]), which names a tag and a commit.
//!
//! The pointer is not trusted. [`resolve`] fetches `SHA256SUMS` and its
//! bundle of the tag that the pointer names, and checks the bundle with the
//! branch identity bound to the commit that the pointer names. The bytes of
//! the pointer must be the index that `SHA256SUMS` lists, so a pointer to
//! another tag or another commit fails: the signature of that tag names
//! another commit, or its `SHA256SUMS` lists another index. Then the set
//! manifest of each wanted architecture is read by its line of the signed
//! `SHA256SUMS`, and each file of the set must have the sum that
//! `SHA256SUMS` gives it. The caller writes the [`Resolved`] value as its
//! pin; later runs use the pin and do not read the pointer again.

use crate::fetch::Fetcher;
use crate::index::{self, Index};
use crate::manifest::{self, Kind, Manifest};
use crate::sigstore::Identity;
use crate::sums::Sums;
use crate::update::{self, SMALL_LIMIT, Source};
use crate::{Error, hex, version};

/// The most bytes of the pointer: the index of podos is 42 kB, with 250
/// files.
pub const MAX_POINTER: usize = 1 << 20;

/// The name of the set manifest of the architecture `arch`.
pub fn set_name(arch: &str) -> String {
    format!("set-{arch}-artifact.json")
}

/// A file of a set with its sum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    /// 64 lowercase hex digits.
    pub sha256: String,
}

/// The set of kernels and images of one architecture, as the signed
/// release gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetPin {
    pub arch: String,
    /// The SHA-256 of `set-ARCH-artifact.json`, from `SHA256SUMS`.
    pub manifest_sha256: String,
    /// The digest of the files of the set ([`manifest::set_digest`]).
    pub set_digest: String,
    /// Each file of the set, sorted by name.
    pub assets: Vec<Asset>,
}

/// The latest release, resolved and verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub tag: String,
    /// The commit of the tag: 40 lowercase hex digits. The signature
    /// names it.
    pub commit: String,
    /// The SHA-256 of `SHA256SUMS`, 64 lowercase hex digits.
    pub sums_sha256: String,
    /// The sets of the wanted architectures, in that order.
    pub sets: Vec<SetPin>,
}

impl Resolved {
    /// The set of `arch`.
    pub fn set(&self, arch: &str) -> Option<&SetPin> {
        self.sets.iter().find(|s| s.arch == arch)
    }
}

/// The latest release of `source`, signed by the workflow `source.workflow`
/// on `branch`, with the sets of `arches`. Nothing of the pointer is used
/// before the signature of the release that it names verified.
pub async fn resolve(fetcher: &Fetcher, source: &Source, branch: &str, arches: &[&str]) -> Result<Resolved, Error> {
    let url = source.latest_file(index::FILE);
    let pointer = fetcher.get(&url, "application/json", MAX_POINTER, SMALL_LIMIT).await?;
    let named = named(&pointer, source)?;
    let who = Identity {
        issuer: source.issuer.clone(),
        ..Identity::github_branch(&source.repo, &source.workflow, branch).at_commit(&named.commit)
    };
    let (verified, _) = update::signed_tag(fetcher, source, &named.tag, vec![who.clone()]).await?;
    let index = verified.index(&pointer)?;
    index.signed_as(&who).map_err(Error::Refused)?;
    if (index.version.as_str(), index.commit.as_deref()) != (named.tag.as_str(), Some(named.commit.as_str())) {
        return Err(Error::Refused("the signed index names another tag or commit than the pointer".into()));
    }
    let mut sets = Vec::new();
    for arch in arches {
        let name = set_name(arch);
        let bytes = fetcher
            .get(&source.file(&named.tag, &name), "application/json", manifest::MOST as usize, SMALL_LIMIT)
            .await?;
        let pin =
            verified.sums.get(&name).map_err(|why| Error::NotFound(format!("{} has no {name}: {why}", named.tag)))?;
        sets.push(set_pin(&manifest::read(&bytes, &pin)?, &verified.sums, &named.tag, arch)?);
    }
    Ok(Resolved { tag: named.tag, commit: named.commit, sums_sha256: hex(&verified.digest), sets })
}

/// The tag and the commit that a pointer names, before any check.
struct Named {
    tag: String,
    commit: String,
}

/// The tag and the commit of the pointer `bytes`, read as an index of the
/// project of `source`. A pointer with no commit cannot be bound to a
/// signature of a branch.
fn named(bytes: &[u8], source: &Source) -> Result<Named, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Refused("the pointer is not text".into()))?;
    let index: Index = index::read(text).map_err(|why| Error::Refused(format!("the pointer: {why}")))?;
    if index.project != source.repo {
        return Err(Error::Refused(format!("the pointer is of {}, not of {}", index.project, source.repo)));
    }
    if !version::valid_tag(&index.version) {
        return Err(Error::Refused(format!("the pointer names the tag {:?}, which is not a tag", index.version)));
    }
    let Some(commit) = index.commit else {
        return Err(Error::Refused(format!("the pointer to {} names no commit", index.version)));
    };
    Ok(Named { tag: index.version, commit })
}

/// The pin of the set `manifest` of `arch` of the release `tag`: it is a
/// set of that release and architecture, and each of its files has the sum
/// of `sums`.
pub fn set_pin(manifest: &Manifest, sums: &Sums, tag: &str, arch: &str) -> Result<SetPin, Error> {
    let name = set_name(arch);
    if manifest.kind() != Kind::Set || manifest.arch != arch || manifest.release != tag {
        return Err(Error::Refused(format!("{name} is not the set of {arch} of {tag}")));
    }
    let digest = manifest.set_digest.clone().unwrap_or_default();
    let mut assets = Vec::new();
    for file in &manifest.files {
        let want = sums.get(&file.asset).map_err(|why| Error::Refused(format!("{name} of {tag}: {why}")))?;
        if hex(&want) != file.sha256 {
            return Err(Error::Refused(format!(
                "{name} gives {} a SHA-256 that SHA256SUMS of {tag} does not",
                file.asset
            )));
        }
        assets.push(Asset { name: file.asset.clone(), sha256: file.sha256.clone() });
    }
    assets.sort_by(|a, b| a.name.cmp(&b.name));
    let manifest_sha256 = hex(&sums.get(&name).map_err(Error::Refused)?);
    Ok(SetPin { arch: arch.to_string(), manifest_sha256, set_digest: digest, assets })
}

#[cfg(test)]
mod tests;
