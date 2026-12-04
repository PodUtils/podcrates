//! The values of a link under a [`Profile`]: the settings of the link, of
//! the ARQ and the handshake timeout of a carrier. Each value is the present
//! one, or longer where the profile needs it (`pod_core::profile`); under
//! [`Profile::DEFAULT`] each value stays.

use std::time::Duration;

use pod_core::profile::{HANDSHAKE_BYTES, Profile};

use crate::arq::ArqSettings;
use crate::frame::HEADER;
use crate::settings::{MIN_FRAME, Settings};

impl Settings {
    /// These settings under `profile`: frames that go in
    /// [`pod_core::profile::RECORD_HOLD`] ([`MIN_FRAME`] at least), a
    /// keepalive of one frame at least, and a dead time of three keepalives
    /// at least and past the longest outage.
    pub fn for_profile(self, profile: &Profile) -> Settings {
        let frame_size = profile.fit(self.frame_size, MIN_FRAME, HEADER);
        let (keepalive, dead_after) = profile.beat(self.keepalive, self.dead_after, frame_size + HEADER);
        Settings { frame_size, keepalive, dead_after, ..self }
    }
}

impl ArqSettings {
    /// These settings under `profile`: the frames in flight that go in
    /// [`pod_core::profile::RECORD_HOLD`] (1 at least), an RTO floor of the
    /// round trip of a full window, a first RTO of the floor at least, and an
    /// RTO ceiling at which the retries outlast the longest outage.
    pub fn for_profile(self, profile: &Profile) -> ArqSettings {
        let in_flight = usize::from(self.window) * self.fragment;
        let window = profile.fit(in_flight, self.fragment, 0) / self.fragment;
        let window = u16::try_from(window).unwrap_or(self.window).clamp(1, self.window);
        let flight = usize::from(window) * self.fragment;
        let rto_floor = self.rto_floor.max(profile.round_trip(flight));
        let rto_initial = self.rto_initial.max(rto_floor);
        // Each retry waits the ceiling at most: together they pass the
        // outage by one round trip.
        let per_retry = profile.outage / u32::from(self.retries.max(1));
        let rto_ceiling = self.rto_ceiling.max(per_retry.saturating_add(rto_floor)).max(rto_initial);
        ArqSettings { window, rto_floor, rto_initial, rto_ceiling, ..self }
    }

    /// The least time from the first send of a frame to the end of the ARQ
    /// with no acknowledgement: the RTO at its floor, then the RTO of each
    /// retry, doubled up to the ceiling.
    pub fn give_up_time(&self) -> Duration {
        let mut rto = self.rto_floor;
        let mut total = rto;
        for _ in 0..self.retries {
            rto = rto.saturating_mul(2).min(self.rto_ceiling);
            total = total.saturating_add(rto);
        }
        total
    }
}

/// The handshake timeout of a carrier under `profile`, from its present
/// `base` (as [`crate::dns::HANDSHAKE_TIMEOUT`]): `base`, or the time of
/// the bytes of a TLS handshake and of two more ways when that is longer.
pub fn handshake_timeout(profile: &Profile, base: Duration) -> Duration {
    let ways = profile.latency.saturating_add(profile.jitter).saturating_mul(2);
    base.max(profile.record_time(HANDSHAKE_BYTES).saturating_add(ways))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_profile_keeps_each_setting_of_the_link() {
        assert_eq!(Settings::default().for_profile(&Profile::DEFAULT), Settings::default());
        assert_eq!(ArqSettings::default().for_profile(&Profile::DEFAULT), ArqSettings::default());
        for base in [Duration::from_secs(10), Duration::from_secs(20)] {
            assert_eq!(handshake_timeout(&Profile::DEFAULT, base), base);
        }
    }

    #[test]
    fn each_setting_under_a_profile_passes_its_check() {
        for profile in Profile::ALL {
            let link = Settings::default().for_profile(&profile);
            assert_eq!(link.check(), Ok(()), "{}", profile.name);
            let arq = ArqSettings::default().for_profile(&profile);
            assert_eq!(arq.check(), Ok(()), "{}", profile.name);
            assert!(arq.give_up_time() > profile.outage, "{}: {:?}", profile.name, arq.give_up_time());
        }
    }

    #[test]
    fn a_profile_never_shortens_a_setting_of_the_caller() {
        let long = Settings {
            keepalive: Duration::from_secs(100),
            dead_after: Duration::from_secs(400),
            ..Settings::default()
        };
        let under = long.for_profile(&Profile::DEGRADED);
        assert_eq!((under.keepalive, under.dead_after), (long.keepalive, long.dead_after));
        // Twice is once.
        assert_eq!(under.for_profile(&Profile::DEGRADED), under);
        let arq = ArqSettings::default().for_profile(&Profile::DEGRADED);
        assert_eq!(arq.for_profile(&Profile::DEGRADED), arq);
    }
}
