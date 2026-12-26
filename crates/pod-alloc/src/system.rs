//! The allocator of the system: powerpc64, each target but Linux with musl,
//! and the feature `system`.

extern crate std;

/// The allocator that this build has.
pub const NAME: &str = "system";

/// The allocator for `#[global_allocator]`.
pub use std::alloc::System as Alloc;

pub(crate) fn idle() {}
