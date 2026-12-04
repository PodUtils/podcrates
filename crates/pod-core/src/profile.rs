//! The profile of a link: what the user says of the road (its bandwidth,
//! latency, loss, jitter, longest outage and reconnection budget), from
//! which each timeout of a link and of a session comes.
//!
//! The user selects the profile; a crate never measures it. Each crate
//! derives its own values from it (`pod_link::Settings::for_profile`,
//! `pod_link::ArqSettings::for_profile`, `pod_link::handshake_timeout`,
//! `pod_session::Settings::for_profile`) by the two rules of this module:
//!
//! * no timeout is less than the time of one record ([`Profile::timeout`]);
//! * the dead time of a link is more than the longest outage
//!   ([`Profile::beat`]).
//!
//! [`Profile::DEFAULT`] derives the values that each crate has with no
//! profile, exactly.

use std::fmt;
use std::time::Duration;

/// The longest time that one record holds the link when a smaller record is
/// possible: a record size is halved down to its smallest until its bytes
/// go in this time ([`Profile::fit`]). A large record on a slow link holds
/// each other stream behind it, and each timeout grows with it.
pub const RECORD_HOLD: Duration = Duration::from_secs(1);

/// The bytes of one TLS handshake with a certificate, both ways: the base of
/// the handshake timeout of a carrier.
pub const HANDSHAKE_BYTES: usize = 4 << 10;

/// The road of a link, as the user states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    /// The name that the user selects (`--link-profile NAME`).
    pub name: &'static str,
    /// The bits each second of the slowest direction. More than 0.
    pub bandwidth: u64,
    /// The time of one way, with no queue.
    pub latency: Duration,
    /// The packets lost, per mille. 0 to 999.
    pub loss: u16,
    /// The most that the latency changes.
    pub jitter: Duration,
    /// The longest time that the road carries nothing, after which it
    /// carries again: the dead time of a link is longer.
    pub outage: Duration,
    /// How long a session waits for a new link after a loss.
    pub reconnect: Duration,
}

impl Profile {
    /// The road of the present values: each derived value is the value of
    /// its crate with no profile.
    pub const DEFAULT: Profile = Profile {
        name: "default",
        bandwidth: 100_000_000,
        latency: Duration::from_millis(20),
        loss: 0,
        jitter: Duration::from_millis(5),
        outage: Duration::from_secs(10),
        reconnect: Duration::from_secs(600),
    };

    /// A radio or a satellite road: 1 kbit/s, 5 % loss, an outage of 60 s.
    pub const DEGRADED: Profile = Profile {
        name: "degraded",
        bandwidth: 1_000,
        latency: Duration::from_millis(300),
        loss: 50,
        jitter: Duration::from_millis(100),
        outage: Duration::from_secs(60),
        reconnect: Duration::from_secs(3600),
    };

    /// Each named profile.
    pub const ALL: [Profile; 2] = [Profile::DEFAULT, Profile::DEGRADED];

    /// The profile of `name`, or `None`.
    pub fn named(name: &str) -> Option<Profile> {
        Profile::ALL.into_iter().find(|profile| profile.name == name)
    }

    /// Each value against its limits.
    pub fn check(&self) -> Result<(), ProfileError> {
        if self.bandwidth == 0 {
            return Err(ProfileError::Bandwidth);
        }
        if self.loss > 999 {
            return Err(ProfileError::Loss(self.loss));
        }
        Ok(())
    }

    /// The time to send `bytes`: their bits at the bandwidth, and on average
    /// the bits sent again for the loss.
    pub fn send_time(&self, bytes: usize) -> Duration {
        let bits = bytes as u128 * 8 * 1_000_000_000 * 1000;
        let rate = u128::from(self.bandwidth.max(1)) * u128::from(1000 - self.loss.min(999));
        let nanos = bits.div_ceil(rate);
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }

    /// The time of one record of `bytes`, from its first bit sent to its last
    /// bit received: [`Profile::send_time`], the latency and the jitter.
    pub fn record_time(&self, bytes: usize) -> Duration {
        self.send_time(bytes).saturating_add(self.latency).saturating_add(self.jitter)
    }

    /// The time of one record of `bytes` and of a small answer to it.
    pub fn round_trip(&self, bytes: usize) -> Duration {
        self.record_time(bytes).saturating_add(self.latency).saturating_add(self.jitter)
    }

    /// `base`, or the time of one record of `bytes` when that is longer.
    pub fn timeout(&self, base: Duration, bytes: usize) -> Duration {
        base.max(self.record_time(bytes))
    }

    /// The interval of a ping and the dead time of a link whose records have
    /// `bytes` at most, from the present `every` and `dead`. The interval is
    /// one record at least. The dead time is three intervals at least, and
    /// more than the longest outage by two records: the record that the
    /// outage cut, and its answer.
    pub fn beat(&self, every: Duration, dead: Duration, bytes: usize) -> (Duration, Duration) {
        let every = self.timeout(every, bytes);
        let record = self.record_time(bytes);
        let past_outage = self.outage.saturating_add(record.saturating_mul(2));
        (every, dead.max(past_outage).max(every.saturating_mul(3)))
    }

    /// The record size from `largest` down to `smallest`, halved until a
    /// record of the size and its `head` goes in [`RECORD_HOLD`]. `largest`
    /// when it is not more than `smallest`.
    pub fn fit(&self, largest: usize, smallest: usize, head: usize) -> usize {
        let mut size = largest;
        while size > smallest && self.send_time(size + head) > RECORD_HOLD {
            size = (size / 2).max(smallest);
        }
        size
    }
}

impl Default for Profile {
    fn default() -> Profile {
        Profile::DEFAULT
    }
}

/// A profile out of its limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    Bandwidth,
    Loss(u16),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProfileError::Bandwidth => f.write_str("a bandwidth of 0 bit/s: give more than 0"),
            ProfileError::Loss(v) => write!(f, "a loss of {v} per mille: give 0 to 999"),
        }
    }
}

impl std::error::Error for ProfileError {}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_profile_sends_one_kib_at_572_bit_s_in_14_3_s() {
        let radio = Profile { bandwidth: 572, loss: 0, ..Profile::DEGRADED };
        let took = radio.send_time(1 << 10);
        assert!(took > Duration::from_millis(14_320) && took < Duration::from_millis(14_330), "{took:?}");
        assert_eq!(radio.record_time(1 << 10), took + radio.latency + radio.jitter);
        assert_eq!(radio.round_trip(1 << 10), radio.record_time(1 << 10) + radio.latency + radio.jitter);
    }

    #[test]
    fn the_loss_of_a_profile_lengthens_each_send() {
        let clean = Profile { loss: 0, ..Profile::DEGRADED };
        // 5 % loss: 1/0.95 of the time.
        assert_eq!(clean.send_time(950), 7600 * MS);
        assert_eq!(Profile::DEGRADED.send_time(950), 8000 * MS);
    }

    #[test]
    fn a_profile_is_found_by_its_name() {
        assert_eq!(Profile::named("default"), Some(Profile::DEFAULT));
        assert_eq!(Profile::named("degraded"), Some(Profile::DEGRADED));
        assert_eq!(Profile::named("fast"), None);
        assert_eq!(Profile::default(), Profile::DEFAULT);
    }

    #[test]
    fn a_profile_with_no_bandwidth_or_all_loss_is_refused() {
        assert!(Profile::ALL.iter().all(|profile| profile.check().is_ok()));
        let none = Profile { bandwidth: 0, ..Profile::DEFAULT };
        assert_eq!(none.check(), Err(ProfileError::Bandwidth));
        assert!(none.send_time(1) > Duration::ZERO, "no division by 0");
        assert_eq!(Profile { loss: 1000, ..Profile::DEFAULT }.check(), Err(ProfileError::Loss(1000)));
    }

    #[test]
    fn the_beat_of_a_profile_outlives_its_outage() {
        let (every, dead) = (Duration::from_secs(10), Duration::from_secs(30));
        assert_eq!(Profile::DEFAULT.beat(every, dead, 16 << 10), (every, dead));
        let (every, dead) = Profile::DEGRADED.beat(every, dead, 1 << 10);
        let record = Profile::DEGRADED.record_time(1 << 10);
        assert!(every >= record && dead >= record);
        assert!(dead > Profile::DEGRADED.outage && dead >= every * 3, "{dead:?}");
        // A record longer than the interval sets the interval.
        let (every, _) = Profile::DEGRADED.beat(Duration::from_secs(1), dead, 1 << 10);
        assert_eq!(every, record);
    }

    #[test]
    fn a_profile_fits_each_record_in_one_second() {
        assert_eq!(Profile::DEFAULT.fit(32 << 10, 1 << 10, 13), 32 << 10);
        assert_eq!(Profile::DEGRADED.fit(32 << 10, 1 << 10, 13), 1 << 10, "the smallest at most");
        let modem = Profile { bandwidth: 56_000, loss: 0, ..Profile::DEFAULT };
        // 56 kbit/s: 7000 bytes in 1 s.
        assert_eq!(modem.fit(32 << 10, 1 << 10, 13), 4 << 10);
        assert_eq!(modem.fit(512, 1 << 10, 13), 512, "a size under the smallest stays");
    }
}
