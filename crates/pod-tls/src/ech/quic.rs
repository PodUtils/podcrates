//! The hello of a QUIC connection under the mode of ECH. A QUIC road reads
//! no HTTPS record and sends no plain hello after a sealed one that failed:
//! it takes the list that a TCP road of the context read ([`Cache::peek`]),
//! and goes plain only where the TCP road goes plain too.

use super::{Lookup, Mode, Outcome, Why, asks, config};
use crate::QuicHello;
use crate::context::Context;
use crate::trust::Trust;

/// The hello of a QUIC connection to `server_name` under `trust`, offering
/// `alpn`, by the mode of `context` and the lists that it keeps.
pub(crate) fn hello(context: &Context, server_name: &str, trust: &Trust, alpn: &[&[u8]]) -> QuicHello {
    let mode = context.ech.mode();
    if !asks(mode, server_name, trust) {
        return QuicHello::Plain;
    }
    let strict = mode == Mode::Strict;
    let strict_words = &context.words().ech_strict;
    let held = |reason: String| match strict {
        true => QuicHello::Held(format!("{server_name}: {reason}; with {strict_words} no plain hello goes over QUIC")),
        false => QuicHello::Held(format!("{server_name}: {reason}; a hello over QUIC would name it in the clear")),
    };
    match context.ech.cache.peek(server_name) {
        Some(Lookup::List(list)) => match config::sealed(context, trust, server_name, &list, alpn) {
            Ok(sealed) => QuicHello::Sealed(sealed),
            Err(why) if strict => held(why),
            // The TCP road's sealed hello fails the same, and its plain
            // hello comes next.
            Err(_) => QuicHello::Plain,
        },
        // The TCP road sends a plain hello too, but under strict.
        Some(Lookup::None(_)) if !strict => QuicHello::Plain,
        Some(Lookup::None(why)) => held(outcome(why).reason()),
        None => held("no TCP road read its HTTPS record".into()),
    }
}

/// The outcome of a lookup that gave no list.
fn outcome(why: Why) -> Outcome {
    match why {
        Why::NotPublished => Outcome::NotPublished,
        Why::ReadFailed(why) => Outcome::ReadFailed(why),
        Why::Cooled => Outcome::Cooled,
    }
}

#[cfg(test)]
#[path = "quic_tests.rs"]
mod tests;
