//! The ids of the sessions of one node's socket on the reverse road.
//!
//! A frame of a session that the role closed can come long after the Close: a
//! slow way up holds it. The role must know its id then, and it must not keep
//! each id for that. So an id has a number, which counts up, and a tag: the
//! first 8 bytes of HMAC-SHA256 of the number, under a key of this socket
//! alone. The id is 32 lowercase hex digits, the tag first.
//!
//! An id is no credential: a socket reaches the sessions of its own node alone.
//! The tag keeps what a random id gave. Nobody can name the id of another
//! session, and no two sockets, relays or runs give the same id, so a node of
//! several relays can keep its sessions by id.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

/// The hex digits of the tag, and of the number after it.
const HALF: usize = 16;

/// The ids that the role gave on one socket.
pub struct Ids {
    key: Zeroizing<[u8; 32]>,
    last: u64,
}

impl core::fmt::Debug for Ids {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Ids(..)")
    }
}

impl Ids {
    /// No id yet, under `key`: 32 random bytes that the caller draws for each
    /// socket.
    pub fn new(key: [u8; 32]) -> Ids {
        Ids { key: Zeroizing::new(key), last: 0 }
    }

    fn keyed(&self, number: u64) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key[..]).expect("HMAC takes a key of any length");
        mac.update(&number.to_be_bytes());
        mac
    }

    /// The next id; `None` once each number was given.
    pub fn draw(&mut self) -> Option<String> {
        self.last = self.last.checked_add(1)?;
        let tag = self.keyed(self.last).finalize().into_bytes();
        let tag: String = tag.iter().take(HALF / 2).map(|b| format!("{b:02x}")).collect();
        Some(format!("{tag}{:016x}", self.last))
    }

    /// Whether [`Ids::draw`] gave `id`. The tag is compared in constant time.
    pub fn gave(&self, id: &str) -> bool {
        let Some((tag, number)) = id.split_at_checked(HALF) else { return false };
        let (Ok(tag), Ok(number)) = (u64::from_str_radix(tag, 16), u64::from_str_radix(number, 16)) else {
            return false;
        };
        (1..=self.last).contains(&number) && self.keyed(number).verify_truncated_left(&tag.to_be_bytes()).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_socket_knows_each_id_that_it_gave_and_no_other() {
        let (mut ids, mut other) = (Ids::new([1; 32]), Ids::new([2; 32]));
        let given: Vec<String> = (0..1000).map(|_| ids.draw().unwrap()).collect();
        assert!(given.iter().all(|id| ids.gave(id) && id.len() == 32), "each one, however old");
        assert!(given.iter().all(|id| id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))));
        assert_ne!(other.draw().unwrap(), given[0], "the first id of another socket");
        assert!(!other.gave(&given[0]) && !ids.gave("") && !ids.gave(&"0".repeat(32)));
        // The number of another session with the tag of one's own.
        let guessed = format!("{}{}", &given[4][..HALF], &given[5][HALF..]);
        assert!(!ids.gave(&guessed), "nobody names the next id");
        // An id that the socket gives later is not given yet.
        let mut same = Ids::new([1; 32]);
        assert!(!same.gave(&given[0]));
        assert_eq!(same.draw().unwrap(), given[0]);
        assert!(same.gave(&given[0]) && !same.gave(&given[1]));
        assert_eq!(format!("{ids:?}"), "Ids(..)");
    }
}
