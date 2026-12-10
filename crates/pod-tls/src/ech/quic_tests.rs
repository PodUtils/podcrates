//! The hello of a QUIC connection by the mode and the lists kept: plain
//! with ECH off, sealed with a list that a TCP road read, held where a
//! plain hello would name a host that the TCP road seals or that strict
//! keeps from a plain hello.

use std::sync::Arc;
use std::time::Duration;

use super::super::road::tests::{LIST, unhex, words};
use super::*;
use crate::Settings;

const NAME: &str = "relay.example.org";
const ALPN: &[u8] = b"podssh-relay/1";

fn context(mode: Mode) -> Context {
    let context = Context::new(Arc::new(crate::crypto::provider()), Settings::new(words()));
    context.ech().set_mode(mode);
    context
}

fn hello_of(context: &Context) -> QuicHello {
    context.quic_hello(NAME, &Trust::Default, &[ALPN])
}

/// ECH off: plain, whatever the cache keeps; an address is never sealed.
#[test]
fn with_ech_off_the_quic_hello_is_plain() {
    let off = context(Mode::Off);
    off.ech().cache().remember(NAME, unhex(LIST), Duration::from_secs(300));
    assert!(matches!(hello_of(&off), QuicHello::Plain));
    let strict = context(Mode::Strict);
    assert!(matches!(strict.quic_hello("192.0.2.7", &Trust::Default, &[ALPN]), QuicHello::Plain));
}

/// A list kept for the name seals the hello, in each mode that asks for
/// it, with TLS 1.3 alone and the ALPN asked for.
#[test]
fn a_list_kept_for_the_name_seals_the_quic_hello() {
    for mode in [Mode::On, Mode::Strict] {
        let context = context(mode);
        context.ech().cache().remember(NAME, unhex(LIST), Duration::from_secs(300));
        match hello_of(&context) {
            QuicHello::Sealed(config) => {
                assert_eq!(config.alpn_protocols, vec![ALPN.to_vec()], "{mode:?}");
                assert!(config.check_quic().is_ok(), "QUIC takes it: {mode:?}");
            }
            other => panic!("{mode:?}: {other:?}"),
        }
    }
}

/// No list read yet: held in each mode. A name that publishes none: plain
/// under on, as the TCP road goes plain; held under strict, in the words
/// of the variable.
#[test]
fn a_name_with_no_list_is_held_or_plain_as_the_tcp_road_goes() {
    for mode in [Mode::On, Mode::Strict] {
        match hello_of(&context(mode)) {
            QuicHello::Held(why) => {
                assert!(why.contains("no TCP road read its HTTPS record") && why.starts_with(NAME), "{why}")
            }
            other => panic!("{mode:?}: {other:?}"),
        }
    }
    let on = context(Mode::On);
    let read = read_no_list(&on);
    assert_eq!(read, Lookup::None(Why::NotPublished));
    assert!(matches!(hello_of(&on), QuicHello::Plain));
    let strict = context(Mode::Strict);
    read_no_list(&strict);
    match hello_of(&strict) {
        QuicHello::Held(why) => {
            assert!(why.contains("publishes no list") && why.contains("PODSSH_ECH=strict"), "{why}")
        }
        other => panic!("{other:?}"),
    }
}

/// The read of a record that holds no list, as a TCP road made it.
fn read_no_list(context: &Context) -> Lookup {
    let runtime = tokio::runtime::Builder::new_current_thread().build().expect("a runtime");
    runtime.block_on(context.ech().cache().lookup(NAME, || std::future::ready(Ok(None))))
}
