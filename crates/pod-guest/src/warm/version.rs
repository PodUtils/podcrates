//! The version of the emulator, from the line of `qemu-system-* --version`.

use std::fmt;

/// The version `MAJOR.MINOR.MICRO` of a QEMU. The order is the order of
/// the releases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QemuVersion {
    pub major: u32,
    pub minor: u32,
    pub micro: u32,
}

/// The text before each version.
const MARK: &str = "QEMU emulator version ";

impl QemuVersion {
    pub const fn new(major: u32, minor: u32, micro: u32) -> QemuVersion {
        QemuVersion { major, minor, micro }
    }

    /// The version in the first line of `text` that reads `QEMU emulator
    /// version X.Y.Z` (a build string after it is not read; a missing micro
    /// is 0). `None` where no line has a version with a major and a minor
    /// number.
    pub fn parse(text: &str) -> Option<QemuVersion> {
        text.lines().find_map(|line| {
            let rest = line[line.find(MARK)? + MARK.len()..].trim_start().trim_start_matches('v');
            // The number is the first word: the build string follows it.
            let word = rest.split_whitespace().next()?;
            let mut part = word.split('.').map(number);
            let (major, minor) = (part.next()??, part.next()??);
            // `10.2.1` and `11.0.0-rc2`: a micro that does not read is 0.
            let micro = part.next().flatten().unwrap_or(0);
            Some(QemuVersion { major, minor, micro })
        })
    }

    /// True where this version is `major.minor` or later.
    pub fn at_least(self, major: u32, minor: u32) -> bool {
        (self.major, self.minor) >= (major, minor)
    }
}

/// The digits at the start of `part`.
fn number(part: &str) -> Option<u32> {
    let end = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
    part[..end].parse().ok()
}

impl fmt::Display for QemuVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.micro)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Option<QemuVersion> {
        QemuVersion::parse(text)
    }

    #[test]
    fn a_line_gives_its_version() {
        assert_eq!(v("QEMU emulator version 9.2.0"), Some(QemuVersion::new(9, 2, 0)));
        assert_eq!(v("QEMU emulator version 10.2.1\nCopyright (c) 2003-2025"), Some(QemuVersion::new(10, 2, 1)));
        assert_eq!(v("\n  QEMU emulator version 11.1.3 (v11.1.3)\n"), Some(QemuVersion::new(11, 1, 3)));
    }

    #[test]
    fn a_build_string_is_not_read() {
        assert_eq!(v("QEMU emulator version 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.18)"), Some(QemuVersion::new(8, 2, 2)));
        // A package version with no micro number, and a release candidate.
        assert_eq!(v("QEMU emulator version 9.2 (Debian 1:9.2+dfsg-1)"), Some(QemuVersion::new(9, 2, 0)));
        assert_eq!(v("QEMU emulator version 11.0.0-rc2"), Some(QemuVersion::new(11, 0, 0)));
        assert_eq!(v("QEMU emulator version 10.1.0-rc1 (podos 2026.12.1)"), Some(QemuVersion::new(10, 1, 0)));
        assert_eq!(v("QEMU emulator version 10.2.1 (podos-static 1.2.3)"), Some(QemuVersion::new(10, 2, 1)));
    }

    #[test]
    fn a_text_with_no_version_gives_none() {
        for text in [
            "",
            "garbage",
            "QEMU emulator version",
            "QEMU emulator version ",
            "QEMU emulator version unknown",
            "QEMU emulator version 9",
            "QEMU emulator version 9.x.1",
            "QEMU emulator version 99999999999.1.0",
            "qemu-img version 9.2.0",
            "\u{0}\u{ff}",
        ] {
            assert_eq!(v(text), None, "{text:?}");
        }
        // The first line with a version wins, after a line with none.
        assert_eq!(v("QEMU emulator version x\nQEMU emulator version 7.1.0"), Some(QemuVersion::new(7, 1, 0)));
    }

    #[test]
    fn the_order_is_the_order_of_the_releases() {
        assert!(QemuVersion::new(10, 2, 1) < QemuVersion::new(11, 0, 0));
        assert!(QemuVersion::new(7, 1, 0) < QemuVersion::new(7, 1, 1));
        assert!(QemuVersion::new(9, 10, 0) > QemuVersion::new(9, 2, 0));
        assert!(QemuVersion::new(7, 1, 0).at_least(7, 1));
        assert!(QemuVersion::new(7, 2, 0).at_least(7, 1));
        assert!(!QemuVersion::new(7, 0, 9).at_least(7, 1));
        assert_eq!(QemuVersion::new(11, 1, 3).to_string(), "11.1.3");
    }
}
