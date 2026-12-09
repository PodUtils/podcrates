//! The mint for the members of a net (podssh T-455; feature `net`): a member
//! of the net's document proves itself by its key's signature of the relay's
//! challenge, and mints a token and makes a pair as far as the net's policy
//! lets it reach `relay:NODE`, this relay's member by its name, or
//! `relay:*`; with no policy each member mints. The caller reads the
//! document and checks its owner's signature for each request
//! (`pod_identity::net::sign`), so that a member that a newer document
//! removed is refused from that serial on; a token that it minted before
//! lives on, as the tokens of a list's key do.

use pod_identity::PublicKey;
use pod_identity::net::Doc;
use pod_identity::net::policy::{self, Want};

/// The verdict of `doc`, at `now` (seconds since 1970), on the key `peer`
/// at the relay of the member `me` (none: a relay that is no member): the
/// member's words, or why it may not mint. A key that is no member hears
/// neither the net's name nor its members.
pub fn verdict(doc: &Doc, now: i64, me: Option<&PublicKey>, peer: &PublicKey) -> Result<String, String> {
    let Some(member) = doc.member_of_key(peer) else {
        let print = peer.fingerprint();
        return Err(format!(
            "the key {print} is not a member of the net that this relay holds (serial {})",
            doc.serial
        ));
    };
    if doc.expires <= now {
        return Err(ended(doc));
    }
    let mine = me.and_then(|me| doc.member_of_key(me)).map(|m| m.name.as_str());
    policy::check(doc, member, Want::Relay(mine))?;
    Ok(format!("the member {} of the net {} (serial {})", member.name, doc.name, doc.serial))
}

/// Whom `doc`, held in the file `place`, lets mint at `now`, in the words
/// of the daemon's first line; `Err` for a document that ended.
pub fn shown(doc: &Doc, place: &str, now: i64, me: Option<&PublicKey>) -> Result<String, String> {
    if doc.expires <= now {
        return Err(ended(doc));
    }
    let mine = me.and_then(|me| doc.member_of_key(me));
    let reach = match mine {
        Some(member) => format!("relay:{} or relay:*", member.name),
        None => "relay:*".to_string(),
    };
    let how = match &doc.policy {
        None => "each of them, as the net has no policy".to_string(),
        Some(policy) => format!("those that the {} rules of its policy let reach {reach}", policy.rules.len()),
    };
    let count = match doc.members.len() {
        1 => "1 member".to_string(),
        n => format!("{n} members"),
    };
    Ok(format!(
        "the members of the net {} (serial {}, {count}, {place}): {how}, the document read again for each request",
        doc.name, doc.serial
    ))
}

/// Each member of `doc` at `now`, also one that the policy refuses: a share
/// too small for each, never a member left out; 0 for a document that
/// ended.
pub fn count(doc: &Doc, now: i64) -> usize {
    if doc.expires > now { doc.members.len() } else { 0 }
}

/// The words of a document that ended.
pub fn ended(doc: &Doc) -> String {
    let ms = u64::try_from(doc.expires).unwrap_or(0).saturating_mul(1000);
    // The end is in whole seconds: the form of `ssh-keygen`'s times.
    let at = crate::middleware::shape::rfc3339(ms).replacen(".000Z", "Z", 1);
    format!(
        "the net {}'s document (serial {}) that this relay holds ended at {at}; its owner renews it with podssh \
         net renew",
        doc.name, doc.serial
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const OWNER: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK256HKqRevusutQtpYlDW6gGC1nJ6RZeBYo/4lr3vRM";

    /// The key of `seed`, as the members of [`doc_with`] hold them.
    fn key(seed: u8) -> PublicKey {
        PublicKey::parse(&format!("{seed:02x}").repeat(32)).unwrap()
    }

    /// The net home, serial 2, of lab (the relay's node), laptop and phone,
    /// with `policy`, if one; it ends at `expires`.
    fn doc_with(policy: Option<Value>, expires: i64) -> Doc {
        let member =
            |name: &str, seed: u8| json!({"name": name, "key": format!("{seed:02x}").repeat(32), "roles": ["node"]});
        let mut whole = json!({
            "podssh-net": 1, "name": "home", "serial": 2, "issued": 1_793_577_700, "expires": expires,
            "owner": OWNER, "requires": [],
            "members": [member("lab", 0x21), member("laptop", 0x31), member("phone", 0x41)],
        });
        if let Some(policy) = policy {
            whole["policy"] = policy;
        }
        Doc::parse(whole.to_string().as_bytes()).unwrap()
    }

    const LATER: i64 = 4_102_444_800;
    const NOW: i64 = 1_793_577_800;

    #[test]
    fn each_member_mints_with_no_policy_and_a_stranger_hears_no_name() {
        let doc = doc_with(None, LATER);
        let at_lab = |peer: u8| verdict(&doc, NOW, Some(&key(0x21)), &key(peer));
        assert_eq!(at_lab(0x31).unwrap(), "the member laptop of the net home (serial 2)");
        assert!(at_lab(0x41).is_ok() && verdict(&doc, NOW, None, &key(0x41)).is_ok(), "a relay that is no member");
        let stranger = at_lab(0x51).unwrap_err();
        assert_eq!(
            stranger,
            format!("the key {} is not a member of the net that this relay holds (serial 2)", key(0x51).fingerprint())
        );
        assert!(!stranger.contains("home"), "{stranger}");
        assert_eq!(count(&doc, NOW), 3);
        let words = shown(&doc, "/var/lib/podrelay/net.doc", NOW, None).unwrap();
        assert_eq!(
            words,
            "the members of the net home (serial 2, 3 members, /var/lib/podrelay/net.doc): each of them, as the net \
             has no policy, the document read again for each request"
        );
    }

    #[test]
    fn the_policy_names_the_relay_by_its_node_or_by_relay_star() {
        let doc = doc_with(
            Some(json!({"rules": [
                {"from": ["laptop"], "to": ["relay:lab"]},
                {"from": ["phone"], "to": ["relay:*"]},
            ]})),
            LATER,
        );
        assert!(verdict(&doc, NOW, Some(&key(0x21)), &key(0x31)).is_ok(), "laptop at lab's relay");
        let refused = verdict(&doc, NOW, None, &key(0x31)).unwrap_err();
        assert_eq!(refused, "no rule of the net home's policy (serial 2) lets laptop reach relay:*");
        assert!(verdict(&doc, NOW, None, &key(0x41)).is_ok(), "phone at a relay that is no member");
        assert!(verdict(&doc, NOW, Some(&key(0x21)), &key(0x41)).is_ok(), "phone at lab's relay");
        // The relay's own node, which no rule lets mint.
        let lab = verdict(&doc, NOW, Some(&key(0x21)), &key(0x21)).unwrap_err();
        assert!(
            lab.starts_with("no rule of the net home's policy") && lab.ends_with("lets lab reach relay:lab"),
            "{lab}"
        );
        let words = shown(&doc, "net.doc", NOW, Some(&key(0x21))).unwrap();
        assert!(words.contains("those that the 2 rules of its policy let reach relay:lab or relay:*"), "{words}");
    }

    #[test]
    fn a_document_that_ended_lets_no_member_mint() {
        let doc = doc_with(None, NOW - 1);
        let why = verdict(&doc, NOW, None, &key(0x31)).unwrap_err();
        assert_eq!(
            why,
            "the net home's document (serial 2) that this relay holds ended at 2026-11-02T00:03:19Z; its owner \
             renews it with podssh net renew"
        );
        assert!(verdict(&doc, NOW, None, &key(0x51)).unwrap_err().contains("is not a member"), "a stranger first");
        assert_eq!((count(&doc, NOW), shown(&doc, "net.doc", NOW, None)), (0, Err(why)));
    }
}
