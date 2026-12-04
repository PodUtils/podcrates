//! The table of the profiles of a road: each timeout that a [`Profile`]
//! gives to a link, to its ARQ, to the handshake of a carrier and to a
//! session, with the time of one record (PodUtils/podnet#823).

use std::time::Duration;

use pod_link::arq::ArqSettings;
use pod_link::{MIN_FRAME, Profile, Settings, handshake_timeout};

/// The handshake timeout of the dns carrier with no profile.
const HANDSHAKE: Duration = Duration::from_secs(20);

/// One row: the derived values, in milliseconds.
struct Row {
    profile: Profile,
    /// The time of the longest record of the profile: a frame of the link or
    /// a `DATA` record of the session.
    record: u128,
    keepalive: u128,
    link_dead: u128,
    rto_floor: u128,
    rto_initial: u128,
    rto_ceiling: u128,
    give_up: u128,
    handshake: u128,
    ping: u128,
    session_dead: u128,
    resume: u128,
}

const ROWS: [Row; 2] = [
    Row {
        profile: Profile::DEFAULT,
        record: 27,
        keepalive: 10_000,
        link_dead: 30_000,
        rto_floor: 200,
        rto_initial: 1_000,
        rto_ceiling: 8_000,
        give_up: 36_600,
        handshake: 20_000,
        ping: 10_000,
        session_dead: 30_000,
        resume: 600_000,
    },
    Row {
        profile: Profile::DEGRADED,
        record: 9_132,
        keepalive: 10_000,
        link_dead: 78_181,
        rto_floor: 9_423,
        rto_initial: 9_423,
        rto_ceiling: 16_923,
        give_up: 144_808,
        handshake: 35_692,
        ping: 10_000,
        session_dead: 78_265,
        resume: 3_600_000,
    },
];

#[test]
fn each_timeout_of_a_profile_holds_one_record_and_outlives_the_outage() {
    for row in ROWS {
        let profile = row.profile;
        let name = profile.name;
        let link = Settings::default().for_profile(&profile);
        let arq = ArqSettings::default().for_profile(&profile);
        let handshake = handshake_timeout(&profile, HANDSHAKE);
        let session = pod_session::Settings::default().for_profile(&profile);
        let frame = profile.record_time(link.frame_size + pod_link::frame::HEADER);
        let data = profile.record_time(session.chunk + pod_session::profile::DATA_HEAD);
        let record = frame.max(data);
        let ms = |d: Duration| d.as_millis();
        let got = [
            ("record", ms(record), row.record),
            ("keepalive", ms(link.keepalive), row.keepalive),
            ("link dead time", ms(link.dead_after), row.link_dead),
            ("RTO floor", ms(arq.rto_floor), row.rto_floor),
            ("first RTO", ms(arq.rto_initial), row.rto_initial),
            ("RTO ceiling", ms(arq.rto_ceiling), row.rto_ceiling),
            ("ARQ give-up time", ms(arq.give_up_time()), row.give_up),
            ("handshake", ms(handshake), row.handshake),
            ("ping", ms(session.ping_every), row.ping),
            ("session dead time", ms(session.dead_after), row.session_dead),
            ("resume deadline", ms(session.resume_deadline), row.resume),
        ];
        for (what, got, want) in got {
            assert_eq!(got, want, "{name}: the {what}");
        }
        // Ask 3: no timeout is less than the time of one record.
        let timeouts = [
            link.keepalive,
            link.dead_after,
            arq.rto_floor,
            arq.rto_initial,
            arq.rto_ceiling,
            handshake,
            session.ping_every,
            session.dead_after,
            session.resume_deadline,
        ];
        for timeout in timeouts {
            assert!(timeout >= record, "{name}: a timeout of {timeout:?} under a record of {record:?}");
        }
        // Ask 3: the dead time is more than the longest outage.
        for (what, dead) in [("link", link.dead_after), ("session", session.dead_after), ("ARQ", arq.give_up_time())] {
            assert!(dead > profile.outage, "{name}: the {what} is dead after {dead:?}, in the outage");
        }
        assert_eq!(link.check(), Ok(()), "{name}");
        assert_eq!(arq.check(), Ok(()), "{name}");
    }
}

#[test]
fn the_degraded_profile_sends_the_smallest_records() {
    let link = Settings::default().for_profile(&Profile::DEGRADED);
    let arq = ArqSettings::default().for_profile(&Profile::DEGRADED);
    let session = pod_session::Settings::default().for_profile(&Profile::DEGRADED);
    assert_eq!(link.frame_size, MIN_FRAME);
    assert_eq!(arq.window, 1, "one fragment of 1 KiB takes 8.6 s");
    assert_eq!(session.chunk, pod_session::profile::SMALLEST_CHUNK);
}
