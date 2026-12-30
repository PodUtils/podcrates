//! The node's check of a grant (podssh T-226), in this order: the form; the key that
//! the channel proved is the certificate's; the issuer's signature, and an
//! issuer that the node trusts for what the operator asked; a user
//! certificate; a principal of this node, and of the route asked; the
//! window, which a grant must have, with the skew, and which is no longer
//! than the longest life of the door, from its start and from now; each critical option
//! known, `once@podssh` among them; the list of revoked serials; and last
//! the record of its use, written and synced. Only then is the operator let
//! in, so a crash between the two burns the grant.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::cert::{Cert, USER};
use super::spent::{NotRecorded, Spent};
use super::{ONCE, SKEW_SECS, principal};
use crate::cache::{self, Others};
use pod_e2e::Ask;
use pod_e2e::ends::Issued;
use pod_identity::{KeyName, PublicKey};

/// Whether `issuer` may grant what an operator asks (`Err` is why not): the
/// node's own key, and the keys that its door names, each for what it may
/// reach itself, so that a grant never reaches more than its issuer.
pub type Issuers = dyn Fn(&PublicKey, &Ask) -> Result<(), String> + Send + Sync;

/// A node's door for grants.
#[derive(Clone)]
pub struct Door {
    /// The node's key: its principal, and an issuer of each grant.
    pub node: PublicKey,
    /// The other issuers.
    pub issuers: Arc<Issuers>,
    pub spent: Spent,
    /// A file of revoked serials, read again for each grant.
    pub revoked: Option<PathBuf>,
    /// The longest window of a grant that the door takes, from its start to
    /// its end, and the longest time from now to its end:
    /// [`super::LONGEST`], or the caller's.
    pub longest: Duration,
}

/// A grant that let an operator in: what the node's line says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redeemed {
    pub serial: u64,
    pub key_id: String,
    pub issuer: PublicKey,
}

impl std::fmt::Display for Redeemed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the grant of serial {} (id {:?}) by {}, used now", self.serial, self.key_id, self.issuer)
    }
}

/// The issuer and the serial of a grant are what its session stays by.
impl From<Redeemed> for Issued {
    fn from(redeemed: Redeemed) -> Issued {
        Issued { by: redeemed.issuer, serial: Some(redeemed.serial), line: redeemed.to_string() }
    }
}

impl Door {
    /// Check the grant `blob` of the operator `peer`, which the channel
    /// proved, for what it asked, at `now` (seconds since the epoch), and
    /// record its use: `Ok` once; `Err` is why not, for the node's log.
    pub fn redeem(&self, peer: &PublicKey, ask: &Ask, blob: &[u8], now: u64) -> Result<Redeemed, String> {
        let cert = Cert::from_blob(blob).map_err(|why| format!("not a grant: {why}"))?;
        if cert.key != *peer {
            return Err(format!("the grant is for the key {}, not {peer}, which the channel proved", cert.key));
        }
        if !cert.signed_by_issuer() {
            return Err(format!("the grant's signature does not verify under its issuer's key {}", cert.issuer));
        }
        if cert.issuer != self.node {
            (self.issuers)(&cert.issuer, ask)
                .map_err(|why| format!("its issuer {} is not one of this node's: {why}", cert.issuer))?;
        }
        if cert.kind != USER {
            return Err("a host certificate is no grant: ssh-keygen -s makes one with no -h".into());
        }
        let wanted = match ask {
            Ask::Target => principal(&self.node, None),
            Ask::Route(route) => principal(&self.node, Some(route.as_str())),
            Ask::Exit { .. } => return Err("a grant names a node, or a route of it, never an exit's target".into()),
        };
        if !cert.principals.contains(&wanted) {
            return Err(format!("it names {:?}, not {wanted}", cert.principals));
        }
        window(&cert, now, self.longest)?;
        options(&cert)?;
        if let Some(path) = &self.revoked {
            let revoked = Revoked::read(path).map_err(|why| format!("{why}, so no grant is let in"))?;
            revoked.check(&cert.issuer, cert.serial).map_err(|why| format!("{why} in {}", path.display()))?;
        }
        match self.spent.record(&cert, now) {
            Ok(()) => Ok(Redeemed { serial: cert.serial, key_id: cert.key_id.clone(), issuer: cert.issuer }),
            Err(NotRecorded::Used) => Err(format!("the grant of serial {} was used already", cert.serial)),
            Err(NotRecorded::Failed(why)) => Err(format!("its use could not be recorded, so it is not let in: {why}")),
        }
    }
}

/// A window of its own, which `now` is in, give or take the skew, and which
/// is no longer than `longest`. The issuer writes the start of the window, so
/// the time from now to its end counts too: a wrong start helps nobody.
fn window(cert: &Cert, now: u64, longest: Duration) -> Result<(), String> {
    if cert.valid_before == u64::MAX {
        return Err("it has no end, and a grant needs one: ssh-keygen -V +1h, or podssh node --grant-for".into());
    }
    if now.saturating_add(SKEW_SECS) < cert.valid_after {
        return Err(format!("its window starts in {} s", cert.valid_after - now));
    }
    if now >= cert.valid_before.saturating_add(SKEW_SECS) {
        return Err(format!("its window ended {} s ago", now - cert.valid_before));
    }
    // The skew too: an issuer whose clock is ahead signs the longest life, and
    // ssh-keygen starts a window up to a minute before now.
    let (life, left) = (cert.valid_before.saturating_sub(cert.valid_after), cert.valid_before.saturating_sub(now));
    if life.max(left) > longest.as_secs().saturating_add(SKEW_SECS) {
        return Err(format!(
            "its window is {life} s long and ends in {left} s, and this node takes {} s at most",
            longest.as_secs()
        ));
    }
    Ok(())
}

/// Each critical option is one that this client reads, as OpenSSH refuses a
/// certificate with one that it does not; `once@podssh`, with no data, must
/// be there.
fn options(cert: &Cert) -> Result<(), String> {
    let mut once = false;
    for (name, data) in &cert.critical {
        match name.as_str() {
            ONCE if data.is_empty() => once = true,
            ONCE => return Err(format!("its option {ONCE} carries data, which it has none of")),
            other => return Err(format!("its critical option {other} is not one that this client reads")),
        }
    }
    if !once {
        return Err(format!("it has no critical option {ONCE}: a certificate for SSH logins is no grant"));
    }
    Ok(())
}

/// A file of revoked serials as it was read: a serial on each line, of any
/// issuer, or a fingerprint (or a key) and a serial, of that issuer; `#`
/// starts a comment. [`Door::redeem`] reads the file again for each grant. For
/// the open sessions the caller keeps the last one that it could read, and asks
/// it in `pod_e2e::ends::Node::vouched`, so that a file that cannot be read for a moment
/// ends no session.
#[derive(Debug, Clone, Default)]
pub struct Revoked(Vec<(Option<KeyName>, u64)>);

impl Revoked {
    /// The serials in the file at `path`. A file that is missing, or that
    /// others can change, is an error, as a revocation that is not read must
    /// not let a grant in.
    pub fn read(path: &Path) -> Result<Revoked, String> {
        let text = cache::read_own(path, Others::Read)?.ok_or_else(|| format!("{}: no such file", path.display()))?;
        let lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
        Ok(Revoked(lines.filter_map(serial_of).collect()))
    }

    /// `Err` when the grant `serial` of `issuer` is revoked.
    pub fn check(&self, issuer: &PublicKey, serial: u64) -> Result<(), String> {
        let by = |name: &Option<KeyName>| name.as_ref().is_none_or(|name| name.matches(issuer));
        match self.0.iter().any(|(name, revoked)| *revoked == serial && by(name)) {
            true => Err(format!("its serial {serial} is revoked")),
            false => Ok(()),
        }
    }
}

/// The issuer and the serial of a line; `None` for a line that names none.
fn serial_of(line: &str) -> Option<(Option<KeyName>, u64)> {
    let mut words = line.split_whitespace();
    let first = words.next()?;
    match first.parse() {
        Ok(serial) => Some((None, serial)),
        Err(_) => Some((Some(KeyName::parse(first)?), words.next()?.parse().ok()?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pod_identity::Identity;

    #[test]
    fn a_revoked_serial_is_refused_by_any_issuer_or_by_its_own() {
        let dir = std::env::temp_dir().join(format!("podssh-revoked-{}-{}", std::process::id(), line!()));
        crate::cache::private_dir(&dir).unwrap();
        let issuer = Identity::from_seed(&[2; 32]);
        let path = dir.join("revoked");
        let other = Identity::from_seed(&[3; 32]).public();
        std::fs::write(&path, format!("# revoked\n7\n{} 8\n{} 9\nnot a line\n", issuer.public(), other)).unwrap();
        // Others may read it, never change it, whatever this host's umask.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let revoked = Revoked::read(&path).unwrap();
        assert!(revoked.check(&issuer.public(), 7).unwrap_err().contains("serial 7 is revoked"));
        assert!(revoked.check(&issuer.public(), 8).is_err(), "by its own issuer");
        assert_eq!(revoked.check(&issuer.public(), 9), Ok(()), "revoked by another issuer only");
        assert_eq!(revoked.check(&issuer.public(), 10), Ok(()));
        assert!(Revoked::read(&dir.join("missing")).unwrap_err().contains("no such file"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
