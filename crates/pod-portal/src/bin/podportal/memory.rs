//! The note of a start whose connections can need more memory than the
//! cgroup of the process gives.

use pod_portal::{Note, Settings};

const KIB: u64 = 1024;

/// The note for the memory limit of this process, when it has one that the
/// server can pass.
#[cfg(target_os = "linux")]
pub fn note(settings: &Settings) -> Option<Note> {
    pod_hostprobe::memory::limit().and_then(|limit| over(settings, limit))
}

/// This system has no cgroup.
#[cfg(not(target_os = "linux"))]
pub fn note(_settings: &Settings) -> Option<Note> {
    None
}

/// The note for `limit` bytes, when the server can hold more: both flags,
/// with the values that fit.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn over(settings: &Settings, limit: u64) -> Option<Note> {
    let fits = settings.memory_over(limit)?;
    let mut advice = Vec::new();
    if let Some(connections) = fits.max_connections {
        advice.push(format!("--max-connections {connections}"));
    }
    if let Some(message) = fits.max_message {
        advice.push(format!("--max-message {}KiB", message as u64 / KIB));
    }
    let advice = match advice.is_empty() {
        true => "Give the server more memory.".to_string(),
        false => format!("Give {}.", advice.join(", or ")),
    };
    let mib = |bytes: u64| bytes.div_ceil(KIB * KIB);
    let text = format!(
        "The connections can need {} MiB, and the memory limit is {} MiB. The kernel can then end the server. \
         {advice} A client that sends a message over --max-message loses its connection with the code 1009.",
        mib(fits.most),
        limit / (KIB * KIB),
    );
    Some(Note::warn("portal.memory").with("most_bytes", fits.most).with("limit_bytes", limit).with("text", text))
}
