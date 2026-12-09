//! The meeting point of iroh at the host of the road (podssh's
//! `serve/meet_iroh.rs`, its `admits` and its `Door`): where the road mints
//! for keys, iroh's relay admits the endpoints whose keys the mint admits,
//! the keys of its list and the members of its net, as an endpoint's key is
//! a key of `pod-identity`. The hook runs after iroh's handshake, which
//! proves the key; the gate of the `iroh` token runs before the upgrade
//! (`pod_iroh::serve::Gate`). The list is read again for each client, as for
//! each mint.

use std::sync::Arc;

use pod_core::{Event, Events};
use pod_identity::PublicKey;
use pod_iroh::serve::Door;

use super::{Mint, keys};

/// Whether iroh's relay admits the endpoint of `key`, as `mint` admits a
/// key: anyone, or the keys of its list and the members of its net; `Err`
/// says why not.
pub fn admits(mint: &Mint, key: &PublicKey) -> Result<(), String> {
    match keys::whom(mint) {
        Some(whom) => whom.admits(key).map(|_| ()),
        None if matches!(mint, Mint::Anyone) => Ok(()),
        None => Err("this relay admits no iroh endpoint, as it mints for nobody".into()),
    }
}

/// The hook of access of iroh's relay for `mint`, with a line of each
/// endpoint that it admits or refuses; none for a mint that asks no key,
/// where the gate of the token alone decides.
pub fn door(mint: Mint, events: Arc<dyn Events>) -> Option<Door> {
    if !mint.keyed() {
        return None;
    }
    Some(Door::new(move |key| {
        let verdict = admits(&mint, key);
        let line = match &verdict {
            Ok(()) => format!("iroh: the endpoint {} is up", key.fingerprint()),
            Err(why) => format!("iroh: refused the endpoint {}: {why}", key.fingerprint()),
        };
        events.event(Event::info(crate::event::IROH, line));
        verdict
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssh::keys::List;
    use pod_identity::Identity;

    #[test]
    fn whom_it_admits_follows_the_mint() {
        let (listed, other) = (Identity::from_seed(&[1; 32]).public(), Identity::from_seed(&[2; 32]).public());
        assert_eq!(admits(&Mint::Anyone, &other), Ok(()));
        let why = admits(&Mint::Nobody, &listed).expect_err("nobody");
        assert!(why.contains("mints for nobody"), "{why}");
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-meet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("allow");
        std::fs::write(&path, format!("{} the listed key\n", listed.fingerprint())).unwrap();
        let mint = Mint::Keys(List::File(path));
        assert_eq!(admits(&mint, &listed), Ok(()));
        let why = admits(&mint, &other).expect_err("a key off the list");
        assert!(why.contains(&other.fingerprint()), "{why}");
        // The door of a keyed mint says each verdict; a mint that asks no
        // key has none.
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let told = said.clone();
        let events: Arc<dyn Events> = Arc::new(move |event: Event| told.lock().unwrap().push(event.to_string()));
        let door = door(mint, events.clone()).expect("a keyed mint has a door");
        assert_eq!(door.admits(&listed), Ok(()));
        assert!(door.admits(&other).is_err());
        let said = said.lock().unwrap().clone();
        assert!(said[0].contains(&format!("iroh: the endpoint {} is up", listed.fingerprint())), "{said:?}");
        assert!(said[1].contains(&format!("iroh: refused the endpoint {}", other.fingerprint())), "{said:?}");
        assert!(super::door(Mint::Anyone, events.clone()).is_none() && super::door(Mint::Nobody, events).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
