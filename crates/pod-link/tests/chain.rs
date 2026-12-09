//! The chain of a `CarrierError` says each cause once and with no
//! " (os error N)", for each kind with an I/O source and a `Failure` source.

use std::io;

use pod_core::failure::chain_of;
use pod_core::{Class, Failure, Stage};
use pod_link::{CarrierError, CarrierErrorKind};

fn once(chain: &str, word: &str) {
    assert_eq!(chain.matches(word).count(), 1, "{chain}");
    assert!(!chain.contains("os error"), "{chain}");
}

#[test]
fn the_chain_of_a_carrier_error_with_an_io_source_has_each_cause_once() {
    let refused = || io::Error::from_raw_os_error(111);
    let rows = [
        CarrierError::connect("tcp", "connect 127.0.0.1:9", refused()),
        CarrierError::bind("tcp", "127.0.0.1:9".parse().unwrap(), io::Error::from_raw_os_error(98)),
        CarrierError::io("unix", "connect /run/x", io::Error::from_raw_os_error(2)),
        CarrierError::with_source("tcp", CarrierErrorKind::Io(io::ErrorKind::TimedOut), "read", refused()),
        CarrierError::connect("tcp", "connect 127.0.0.1:9", io::Error::from_raw_os_error(13)),
    ];
    for e in rows {
        let word = pod_core::text::plain(&std::error::Error::source(&e).unwrap().to_string());
        let chain = chain_of(&e);
        once(&chain, &word);
        assert_eq!(chain, e.to_string());
    }
}

#[test]
fn the_chain_of_a_carrier_error_with_a_failure_source_has_each_cause_once() {
    let step = Failure::caused(Stage::Connect, Class::Unavailable, "the way out", io::Error::from_raw_os_error(111));
    let e = CarrierError::with_source("tcp", CarrierErrorKind::NotFound, "connect 127.0.0.1:9", step);
    let word = pod_core::text::plain(&io::Error::from_raw_os_error(111).to_string());
    let chain = chain_of(&e);
    once(&chain, "the way out");
    once(&chain, &word);
}
