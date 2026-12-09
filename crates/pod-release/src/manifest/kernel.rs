//! The rules of the manifest of a kernel and of a build.

use super::{Linking, Manifest};

impl Manifest {
    /// A kernel: at least one CPU, a tuning, and no field of a build.
    pub(super) fn check_kernel(&self) -> Result<(), String> {
        if self.vcpus_max.unwrap_or(0) == 0 {
            return Err("the manifest gives no CPU".into());
        }
        if self.tuning.is_none() {
            return Err("the manifest of a kernel gives no tuning".into());
        }
        if self.upstream.is_some() || self.commit.is_some() || self.build_flags.is_some() {
            return Err("the manifest of a kernel has a field of a build".into());
        }
        self.no_image_or_set_field("kernel")
    }

    /// A build: a version, linking `static`, no field of a kernel, and
    /// `upstream`, `commit` and `build_flags` all three or none.
    pub(super) fn check_build(&self) -> Result<(), String> {
        if self.version.as_deref().is_none_or(|v| !crate::index::plain_name(v)) {
            return Err(format!("the version {:?} is not a name", self.version));
        }
        if self.linking != Linking::Static {
            return Err(format!("the linking of a build is {:?}, not static", self.linking));
        }
        if self.vcpus_max.is_some() || self.tuning.is_some() || self.uml.is_some() {
            return Err("the manifest of a build has a field of a kernel".into());
        }
        self.no_image_or_set_field("build")?;
        match (&self.upstream, &self.commit, &self.build_flags) {
            (None, None, None) => Ok(()),
            (Some(upstream), Some(commit), Some(_)) => {
                if !upstream.starts_with("https://") || upstream.chars().any(|c| c.is_control() || c == ' ') {
                    return Err(format!("the upstream {upstream:?} is not an https:// URL"));
                }
                if !crate::lower_hex(commit, 40..=40) {
                    return Err(format!("the commit {commit:?} is not 40 lowercase hex digits"));
                }
                Ok(())
            }
            _ => Err("the manifest of a build has not all of upstream, commit and build_flags".into()),
        }
    }

    /// A kernel or a build has no field of an image or a set.
    fn no_image_or_set_field(&self, of: &str) -> Result<(), String> {
        if self.has_image_field() || self.has_set_field() {
            return Err(format!("the manifest of a {of} has a field of an image or a set"));
        }
        Ok(())
    }
}
