//! A roots file that does not load stays the typed error of `pod-tls`, so
//! that a consumer names the file and gives the class `Config` with no
//! match of the text (PodUtils/podnet#885).

use std::error::Error;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};

use super::ConnectError;

fn missing_roots() -> (pod_tls::Trust, String) {
    let dir = std::env::temp_dir().join(format!("pod-ws-roots-{}", std::process::id()));
    let file = dir.join("no-such-bundle.pem");
    let path = file.display().to_string();
    (pod_tls::Trust::File(file), path)
}

fn assert_typed(error: &ConnectError, path: &str) {
    let ConnectError::Roots(pod_tls::Error::Bundle { path: named, .. }) = error else {
        panic!("the roots error is not typed: {error:?}")
    };
    assert_eq!(named, path);
    assert_eq!(error.stage_and_class(), (Stage::Tls, Class::Config), "{error}");
    assert!(error.to_string().starts_with(&format!("CA bundle {path}: ")), "{error}");
    let cause = error.source().and_then(|e| e.downcast_ref::<pod_tls::Error>());
    assert!(matches!(cause, Some(pod_tls::Error::Bundle { .. })), "{error:?}");
}

/// The open of a TLS road with a roots file that does not load fails
/// before it dials, with the typed error.
#[tokio::test]
async fn a_roots_file_that_does_not_load_is_a_typed_roots_error() {
    let (trust, path) = missing_roots();
    let way = crate::testing::way();
    let bound = Duration::from_secs(5);
    let error = match way.open_tls("127.0.0.1", 1, "relay.example", &trust, bound, &[]).await {
        Ok(_) => panic!("a missing roots file was taken"),
        Err(e) => e,
    };
    assert_typed(&error, &path);
    let failure = Failure::from(error);
    assert_eq!((failure.stage, failure.class), (Stage::Tls, Class::Config));
    assert_eq!(failure.chain().matches(&path).count(), 1, "{}", failure.chain());
}

/// A handshake over a stream that is open already keeps the same type.
#[tokio::test]
async fn a_handshake_with_a_roots_file_that_does_not_load_is_a_typed_roots_error() {
    let (trust, path) = missing_roots();
    let (stream, _far) = tokio::io::duplex(64);
    let bound = Duration::from_secs(5);
    let error = match crate::testing::way().tls_over(stream, "relay.example", &trust, bound).await {
        Ok(_) => panic!("a missing roots file was taken"),
        Err(e) => e,
    };
    assert_typed(&error, &path);
}
