//! The settings of a session under the [`Profile`] of its road: each
//! timeout is the present one, or longer where the profile needs it
//! (`pod_core::profile`). Under [`Profile::DEFAULT`] each value stays.
//!
//! Both ends of a session select the same profile: each end pings and finds
//! a dead link by its own settings.

use pod_core::Profile;

use super::Settings;
use super::pump::CHUNK;
use super::record::{HEADER, MAX_DATA};

/// The smallest chunk of a slow road: one record of 1 KiB of the
/// application.
pub const SMALLEST_CHUNK: usize = 1 << 10;

/// The head of a `DATA` record: the type byte, the length and the offset.
pub const DATA_HEAD: usize = HEADER + 8;

impl Settings {
    /// These settings under `profile`: a chunk whose record goes in
    /// [`pod_core::profile::RECORD_HOLD`] ([`SMALLEST_CHUNK`] at least), a
    /// ping of one record at least, a dead time of three pings at least and
    /// past the longest outage, and a wait for a new link of the
    /// reconnection budget of the profile.
    pub fn for_profile(self, profile: &Profile) -> Settings {
        let chunk = match self.chunk {
            0 => CHUNK,
            chunk => chunk.min(MAX_DATA),
        };
        let chunk = profile.fit(chunk, SMALLEST_CHUNK, DATA_HEAD);
        let record = chunk + DATA_HEAD;
        let (ping_every, dead_after) = profile.beat(self.ping_every, self.dead_after, record);
        let resume_deadline = profile.timeout(profile.reconnect, record);
        Settings { chunk, ping_every, dead_after, resume_deadline, ..self }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{pump, resume};

    /// Each field that a profile derives, for a comparison.
    fn derived(settings: &Settings) -> (usize, Duration, Duration, Duration) {
        (settings.chunk, settings.ping_every, settings.dead_after, settings.resume_deadline)
    }

    #[test]
    fn the_default_profile_keeps_each_setting_of_the_session() {
        let present = Settings::default();
        assert_eq!(
            (present.chunk, present.ping_every, present.dead_after, present.resume_deadline),
            (pump::CHUNK, pump::PING_EVERY, pump::DEAD_AFTER, resume::RESUME_DEADLINE),
        );
        assert_eq!(derived(&present.for_profile(&Profile::DEFAULT)), derived(&present));
        let slow = Settings { chunk: crate::SLOW_CHUNK, ..present };
        assert_eq!(derived(&slow.for_profile(&Profile::DEFAULT)), derived(&slow));
        let unset = Settings { chunk: 0, ..present };
        assert_eq!(unset.for_profile(&Profile::DEFAULT).chunk, pump::CHUNK);
        assert_eq!(present.beat(), pump::Beat::default());
    }

    #[test]
    fn the_degraded_profile_gives_a_dead_time_past_its_outage() {
        let profile = Profile::DEGRADED;
        let under = Settings::default().for_profile(&profile);
        let record = profile.record_time(under.chunk + DATA_HEAD);
        assert_eq!(under.chunk, SMALLEST_CHUNK);
        assert!(under.ping_every >= record && under.ping_every >= pump::PING_EVERY);
        assert!(under.dead_after > profile.outage && under.dead_after >= under.ping_every * 3);
        assert_eq!(under.resume_deadline, profile.reconnect);
        assert_eq!(derived(&under.for_profile(&profile)), derived(&under), "twice is once");
        assert_eq!(under.beat(), pump::Beat { ping_every: under.ping_every, dead_after: under.dead_after });
    }
}
