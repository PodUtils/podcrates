//! The members of the net of a file, for whom the road mints (podssh
//! T-455; `podrelay serve --mint net`): the signed form of the net's
//! document, read and its owner's signature checked for each request
//! (`pod_identity::net::sign`), and the verdict of
//! `pod_relay_core::ssh::keys::net` on each key. Others may read the file,
//! which holds public keys alone; nobody but its owner and root may change
//! it, as an allowlist is read.

use std::path::{Path, PathBuf};

use pod_core::files::{self as cache, Others};
use pod_identity::PublicKey;
use pod_identity::net::sign::{self, Signed};
use pod_relay_core::ssh::keys::Members;
use pod_relay_core::ssh::keys::net::{count, shown, verdict};

/// The net of the file `path`, at the relay of the member `me` (none for a
/// relay that is no member, which only `relay:*` names).
#[derive(Debug, Clone)]
pub struct NetFile {
    path: PathBuf,
    me: Option<PublicKey>,
}

impl NetFile {
    pub fn new(path: impl Into<PathBuf>, me: Option<PublicKey>) -> NetFile {
        NetFile { path: path.into(), me }
    }

    /// The file of the net's document.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The document held, checked as each member checks one, or why the road
    /// has none to mint by.
    pub fn held(&self) -> Result<Signed, String> {
        let shown = self.path.display();
        let Some(text) = cache::read_own(&self.path, Others::Read)? else {
            return Err(format!(
                "this host holds no net: {shown} does not exist; its owner signs one with podssh net, and puts \
                 its signed form there"
            ));
        };
        sign::verify_signed(text.as_bytes())
            .map_err(|why| format!("the net's document cannot be trusted: {shown}: {why}"))
    }
}

impl Members for NetFile {
    fn mints(&self, key: &PublicKey) -> Result<String, String> {
        // The client never hears the file, nor why it failed: the owner's
        // line of the start and the file itself say it.
        let Ok(held) = self.held() else {
            return Err("this relay holds no net that it can read now, so it mints for no member".into());
        };
        verdict(&held.doc, now(), self.me.as_ref(), key)
    }

    fn shown(&self) -> Result<String, String> {
        let held = self.held()?;
        shown(&held.doc, &self.path.display().to_string(), now(), self.me.as_ref())
    }

    fn count(&self) -> usize {
        self.held().map_or(0, |held| count(&held.doc, now()))
    }
}

/// Seconds since 1970.
fn now() -> i64 {
    i64::try_from(super::super::now_ms() / 1000).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &[u8] = include_bytes!("../../../../pod-identity/src/net/testdata/net.json");
    const SIG: &[u8] = include_bytes!("../../../../pod-identity/src/net/testdata/net.json.sig");
    const BY_OTHER: &[u8] = include_bytes!("../../../../pod-identity/src/net/testdata/by-other.sig");

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-net-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_file_of_the_net_is_read_and_checked_for_each_request() {
        let dir = dir("file");
        let path = dir.join("net.doc");
        let net = NetFile::new(&path, None);
        let none = net.shown().unwrap_err();
        assert!(none.starts_with("this host holds no net: ") && none.contains("does not exist"), "{none}");
        assert_eq!(net.count(), 0);
        let stranger = pod_identity::Identity::from_seed(&[0x62; 32]).public();
        let refused = net.mints(&stranger).unwrap_err();
        assert_eq!(refused, "this relay holds no net that it can read now, so it mints for no member");

        std::fs::write(&path, [DOC, SIG].concat()).unwrap();
        let words = net.shown().unwrap();
        assert!(words.starts_with("the members of the net home (serial 3, 2 members, "), "{words}");
        assert_eq!(net.count(), 2);
        let refused = net.mints(&stranger).unwrap_err();
        assert!(refused.contains("is not a member of the net that this relay holds (serial 3)"), "{refused}");

        // Another key signed it: no member mints, and the start says why.
        std::fs::write(&path, [DOC, BY_OTHER].concat()).unwrap();
        let why = net.shown().unwrap_err();
        assert!(why.starts_with("the net's document cannot be trusted: ") && why.contains("not by its owner"), "{why}");
        assert_eq!(net.count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
