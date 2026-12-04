//! Docker's image manifest schema 1, which the client refuses by name.
//!
//! Docker Hub serves schema 1 for some old tags whatever `Accept:` asks
//! for. The `Docker-Content-Digest` of a signed schema 1 manifest is the
//! digest of its payload without the signatures, not of the bytes. So the
//! digest check of the client reads a true answer as a tamper: the client
//! finds schema 1 before that check.

use serde::Deserialize;

/// The media types of schema 1, signed and not signed.
pub(crate) const MEDIA_SIGNED: &str = "application/vnd.docker.distribution.manifest.v1+prettyjws";
pub(crate) const MEDIA: &str = "application/vnd.docker.distribution.manifest.v1+json";

/// The words of the refusal (`Class::Unsupported`).
pub(crate) const REFUSAL: &str = "this is a schema 1 manifest, which the client does not read: it has no \
     config descriptor, and its digest is of its payload without the signatures, not of the bytes. Use a \
     tag or a digest of a schema 2 or OCI manifest";

/// `true` when the answer is schema 1: its media type says so, or its body
/// has `"schemaVersion": 1`. A body that does not parse is not schema 1
/// here; the parse of the document refuses it later.
pub(crate) fn is(bytes: &[u8], media_type: Option<&str>) -> bool {
    #[derive(Deserialize)]
    struct Peek {
        #[serde(rename = "schemaVersion")]
        schema_version: Option<u32>,
    }
    if media_type.is_some_and(|m| m.eq_ignore_ascii_case(MEDIA_SIGNED) || m.eq_ignore_ascii_case(MEDIA)) {
        return true;
    }
    serde_json::from_slice::<Peek>(bytes).is_ok_and(|p| p.schema_version == Some(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_1_is_found_by_its_media_type_or_by_its_version() {
        assert!(is(b"not json", Some(MEDIA_SIGNED)));
        assert!(is(b"{}", Some("Application/Vnd.Docker.Distribution.Manifest.V1+Json")));
        assert!(is(br#"{"schemaVersion":1,"name":"library/busybox"}"#, None));
        assert!(is(br#"{"schemaVersion":1}"#, Some(crate::spec::MEDIA_DOCKER_MANIFEST)));
        assert!(!is(br#"{"schemaVersion":2}"#, Some(crate::spec::MEDIA_DOCKER_MANIFEST)));
        assert!(!is(br#"{"schemaVersion":"1"}"#, None));
        assert!(!is(b"not json", None));
    }
}
