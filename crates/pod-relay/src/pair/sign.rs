//! The connect token as a person copies it. The relay has no field for the
//! sign that a pair's node serves the resumable layer of `pod-session`, so
//! the text of the token carries it: [`LAYER_MARK`] before the token of such
//! a pair, and the bare token of each other one. An operator that does not
//! read the mark sends the whole text to the relay, which refuses it (`403`):
//! it opens no plain session on a node with the layer.

use zeroize::Zeroizing;

use super::OperatorPart;
use crate::cache::valid_token;

/// The mark before the connect token of a node with the layer. The relays
/// make each token of `[0-9a-z]` or of hex digits, so no token has the `+`.
pub const LAYER_MARK: &str = "layer1+";
/// The start of each mark of the layer, also of a version to come, which has
/// a number and [`MARK_END`] after it.
const MARK_START: &str = "layer";
const MARK_END: char = '+';

impl OperatorPart {
    /// The connect token as a person copies it: after [`LAYER_MARK`] when
    /// [`OperatorPart::layered`] is `Some(true)`, else the bare token. It is
    /// a credential, as the token is. [`read_token_text`] reads it.
    pub fn token_text(&self) -> Zeroizing<String> {
        let mark = if self.layered == Some(true) { LAYER_MARK } else { "" };
        // The whole size at once: a string that grows leaves a copy behind.
        let mut text = Zeroizing::new(String::with_capacity(mark.len() + self.connect_token.len()));
        text.push_str(mark);
        text.push_str(&self.connect_token);
        text
    }
}

/// The connect token of `text`, a text of [`OperatorPart::token_text`], and
/// what it says of the layer: `Some(true)` after [`LAYER_MARK`], `None` (not
/// stated) for a bare token. A mark that this version does not know is
/// refused, as is a token without the shape of one. No error holds a part of
/// `text`.
pub fn read_token_text(text: &str) -> Result<(Zeroizing<String>, Option<bool>), String> {
    let (token, layered) = match text.strip_prefix(LAYER_MARK) {
        Some(token) => (token, Some(true)),
        None => (text, None),
    };
    if has_mark(token) {
        return Err(format!(
            "the connect token has a mark of the layer that this version does not know (it knows {LAYER_MARK}): use a \
             newer version of this program"
        ));
    }
    if !valid_token(token) {
        return Err("the connect token does not have the shape of a token (8 to 4096 visible ASCII characters)".into());
    }
    Ok((Zeroizing::new(token.to_string()), layered))
}

/// Whether `text` starts with a mark of the layer, of any version.
fn has_mark(text: &str) -> bool {
    text.split_once(MARK_END).is_some_and(|(head, _)| head.starts_with(MARK_START))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU8, Ordering};

    use pod_relay_core::ssh::pairs::{Pairs, Random};
    use pod_relay_core::token::{LIFE_MAX_MS, Scope, Secret, mint};

    use super::*;

    const NAME: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "testonlyconnect0000000000000000000000000000000000000000000000000";
    const NOW: i64 = 1_800_000_000_000;

    fn part(layered: Option<bool>) -> OperatorPart {
        let token = Zeroizing::new(TOKEN.to_string());
        let part = OperatorPart::checked("relay.example.org", NAME.into(), token, NOW + 3_600_000, NOW).unwrap();
        OperatorPart { layered, ..part }
    }

    #[test]
    fn the_text_of_a_token_has_the_mark_for_a_node_with_the_layer_alone() {
        assert_eq!(part(Some(true)).token_text().as_str(), format!("layer1+{TOKEN}"));
        for bare in [Some(false), None] {
            assert_eq!(part(bare).token_text().as_str(), TOKEN, "{bare:?}");
        }
        for (layered, read) in [(Some(true), Some(true)), (Some(false), None), (None, None)] {
            let (token, sign) = read_token_text(&part(layered).token_text()).unwrap();
            assert_eq!((token.as_str(), sign), (TOKEN, read), "{layered:?}");
        }
        assert!(!format!("{:?}", part(Some(true))).contains(TOKEN));
    }

    #[test]
    fn an_unknown_mark_is_refused_and_no_error_holds_the_token() {
        for mark in ["layer2+", "layer10+", "layer+", "layer1+layer1+", "layer1+layer2+"] {
            let why = read_token_text(&format!("{mark}{TOKEN}")).expect_err(mark);
            assert!(why.contains("a mark of the layer that this version does not know"), "{mark}: {why}");
            assert!(!why.contains(TOKEN), "{mark}: {why}");
        }
        for text in ["", "short", "layer1+", "layer1+short", "layer1+has a space", "has a space"] {
            let why = read_token_text(text).expect_err(text);
            assert!(why.contains("does not have the shape of a token"), "{text:?}: {why}");
            assert!(!why.contains("short") && !why.contains("space"), "{text:?}: {why}");
        }
    }

    /// Each kind of token that this workspace makes. The bytes of the random
    /// source take each value in turn, so a pair's three tokens show the whole
    /// alphabet of the relay role: a mark with a character outside it cannot
    /// begin a token or be inside one.
    #[test]
    fn no_token_of_a_relay_can_hold_the_mark() {
        let next = AtomicU8::new(0);
        let random: Random = Arc::new(move |out: &mut [u8]| {
            out.iter_mut().for_each(|byte| *byte = next.fetch_add(1, Ordering::Relaxed));
            Ok(())
        });
        let pairs: Pairs = Pairs::new(random);
        let made = pairs.make(NOW as u64).unwrap();
        let of_a_pair = [made.node, made.connect, made.stop];
        let drawn: BTreeSet<char> = of_a_pair.iter().flat_map(|token| token.chars()).collect();
        let alphabet: BTreeSet<char> = ('0'..='9').chain('a'..='z').collect();
        assert_eq!(drawn, alphabet, "the alphabet of a pair's tokens");
        assert!(LAYER_MARK.ends_with(MARK_END) && !alphabet.contains(&MARK_END));

        let secret = Secret::new(&[7; 32]).unwrap();
        let minted = Scope::ALL.map(|scope| mint(&secret, scope, NOW as u64, LIFE_MAX_MS).unwrap());
        let of_a_leg = pod_e2e::legs::token(&[7; 32], 1).to_string();
        for token in of_a_pair.iter().chain(&minted).chain([&of_a_leg]) {
            assert!(!token.contains(MARK_END), "{token}");
            let (read, sign) = read_token_text(token).unwrap();
            assert_eq!((read.as_str(), sign), (token.as_str(), None), "a bare token");
        }
    }

    /// A pair that is renewed or rotated, and the copy of the facade's node,
    /// keep the sign.
    #[test]
    fn each_copy_of_a_pair_keeps_the_sign() {
        let relay = crate::relay::Relay { host: "relay.test".into(), port: 443 };
        let mut pair = crate::pair::Pair::for_node(relay, NAME, TOKEN).unwrap();
        assert_eq!(pair.layered, None, "not stated");
        pair.layered = Some(true);
        assert_eq!(pair.with_expiry(NOW).layered, Some(true));
        assert_eq!(pair.with_stop(TOKEN).layered, Some(true));
        assert_eq!(OperatorPart::of(&pair).layered, Some(true));
        #[cfg(feature = "blocking")]
        assert_eq!(pair.duplicate().layered, Some(true));
    }
}
