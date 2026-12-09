//! The list of deployments that `podrelay serve` signs (podssh's
//! `--deployment`): each `--deployment NAME=HOST[:PORT][,HOST[:PORT]...]`,
//! in order, signed by the Ed25519 key of `--list-key FILE`, made when it is
//! missing. A client that trusts the key (`pod_relay::pool::signed::Keys`)
//! takes those deployments after the default list.

use std::path::Path;
use std::sync::Arc;

use pod_core::entropy::OsEntropy;
use pod_core::{Class, Failure, Stage};
use pod_identity::file::{self, Place};
use pod_relay::pool::signed::{self, Deployment, Signer};

/// The signer of `words`, each a `--deployment`, with the key of `key`; none
/// with no `--deployment`. Its words for the first line, after a comma: the
/// deployments, and the key by its fingerprint, which a client names to
/// trust it.
pub fn install(words: &[String], key: &Path) -> Result<Option<(Arc<Signer>, String)>, Failure> {
    let usage = |why: String| Failure::new(Stage::Host, Class::Usage, why);
    if words.is_empty() {
        return Ok(None);
    }
    let mut deployments: Vec<Deployment> = Vec::new();
    for word in words {
        let found = signed::parse_deployment(word).map_err(|why| usage(format!("--deployment {why}")))?;
        if deployments.iter().any(|d| d.name == found.name) {
            return Err(usage(format!("--deployment {}: two deployments of one name", found.name)));
        }
        deployments.push(found);
    }
    let place = Place::File(key.to_path_buf());
    let loaded = file::load_in(&[], &place, &mut OsEntropy)
        .map_err(|why| Failure::new(Stage::Host, Class::Config, format!("the list's key: {why}")))?;
    let made = if loaded.made { ", made now" } else { "" };
    let names: Vec<String> = deployments.iter().map(|d| format!("{} ({})", d.name, d.shown())).collect();
    let signer = Signer::new(loaded.identity, deployments).map_err(|why| usage(format!("--deployment {why}")))?;
    let print = signer.key().fingerprint();
    let shown = key.display();
    let words = format!(", its list of deployments {} signed by the key {print} of {shown}{made}", names.join(", "));
    Ok(Some((Arc::new(signer), words)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_deployment_is_signed_by_the_key_of_its_file_made_once() {
        let dir = std::env::temp_dir().join(format!("podrelay-list-{}", std::process::id()));
        pod_core::files::private_dir(&dir).unwrap();
        let key = dir.join("relay-list.key");
        assert!(install(&[], &key).unwrap().is_none(), "no --deployment, no list");
        let words = vec!["backup=relay-b.test:8443,relay-c.test".to_string()];
        let (signer, said) = install(&words, &key).unwrap().expect("a list");
        let print = signer.key().fingerprint();
        assert!(
            said.contains(&format!("backup (relay-b.test:8443, relay-c.test) signed by the key {print}")),
            "{said}"
        );
        assert!(said.ends_with(", made now"), "{said}");
        let (again, said) = install(&words, &key).unwrap().expect("a list");
        assert_eq!(again.key(), signer.key(), "the same key, read again");
        assert!(!said.ends_with(", made now"), "{said}");
        let refused = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            install(&words, &key).err().expect("a refusal")
        };
        let twice = refused(&["a=relay-b.test", "a=relay-c.test"]);
        assert!(twice.class == Class::Usage && twice.to_string().contains("two deployments of one name"), "{twice}");
        let bad = refused(&["no-hosts"]);
        assert!(bad.class == Class::Usage && bad.to_string().contains("--deployment "), "{bad}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
