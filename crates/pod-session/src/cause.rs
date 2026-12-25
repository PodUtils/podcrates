//! The reason that a `CLOSE` carries when the application of a side failed.
//! The words are the contract's (`1011 target read failed: ...`, `1011 write
//! failed: ...` of the relay road): a client tells a reset of a target from
//! its clean end. A `CLOSE` with no reason is a clean end. An older peer
//! already reads the reason as text (the frame is the same), and shows it or
//! drops it.

use std::io::Error;

use super::record::cut_reason;

/// The lead of the reason of an application whose read failed.
pub const READ_FAILED: &str = "target read failed";
/// The lead of the reason of an application whose write failed.
pub const WRITE_FAILED: &str = "write failed";

/// The reason of a `CLOSE` after the application's read failed.
pub fn read_failed(e: &Error) -> String {
    cut_reason(&format!("{READ_FAILED}: {}", pod_core::text::io_words(e)))
}

/// The reason of a `CLOSE` after the application's write failed.
pub fn write_failed(e: &Error) -> String {
    cut_reason(&format!("{WRITE_FAILED}: {}", pod_core::text::io_words(e)))
}

/// Whether the reason of a `CLOSE` names a failure of the far end's
/// application, not a clean end.
pub fn is_failure(reason: &str) -> bool {
    [READ_FAILED, WRITE_FAILED].iter().any(|lead| reason.strip_prefix(lead).is_some_and(|rest| rest.starts_with(':')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_has_the_words_of_the_contract_and_no_code_of_the_system() {
        let (code, words) = pod_testkit::os::RESET;
        assert_eq!(read_failed(&Error::from_raw_os_error(code)), format!("target read failed: {words}"));
        assert_eq!(write_failed(&Error::other("pipe closed")), "write failed: pipe closed");
    }

    #[test]
    fn a_failure_is_a_reason_with_a_lead_and_a_cause() {
        assert!(is_failure("target read failed: reset"));
        assert!(is_failure("write failed: broken pipe"));
        for other in ["", "the target ended", "write failed", "target read failedx: a"] {
            assert!(!is_failure(other), "{other:?}");
        }
    }
}
