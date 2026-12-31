use std::time::SystemTime;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;
use crate::testing::{BANNER, Dir, HELLO, Host, Road, Served, client, login, settings, soon, timed, until};

/// Nothing ahead, then one ahead: the target sees no connection until the first
/// byte, and the next connection waits soon.
#[tokio::test]
async fn a_login_takes_the_connection_that_waits_and_the_next_one_comes() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("ahead"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (target, told) = client(&dir, served.at);
    login(&mut target.open().await.unwrap()).await;
    assert_eq!((told.count(event::DIALED), told.count(event::TAKEN)), (1, 0));

    let held = target.hold();
    told.until(event::WAITING, 1).await;
    assert_eq!((served.portal.status().ahead, host.logins()), (1, 1), "the target has no connection yet");
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    assert_eq!((told.count(event::DIALED), told.count(event::TAKEN), host.logins()), (1, 1, 2));
    told.until(event::WAITING, 2).await;
    login(&mut target.open().await.unwrap()).await;

    // The caller needs none any more.
    told.until(event::WAITING, 3).await;
    drop(held);
    until("no connection ahead", || served.portal.status().ahead == 0).await;
    login(&mut target.open().await.unwrap()).await;
    assert_eq!(told.count(event::DIALED), 2);
}

/// Two callers at one moment get two connections.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_is_given_one_time() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("two"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (target, told) = client(&dir, served.at);
    let _held = target.hold();
    for round in 1..=20 {
        until("a connection ahead", || target.0.place.lock().is_some()).await;
        let callers: Vec<_> = (0..4)
            .map(|caller: u8| {
                let target = target.clone();
                tokio::spawn(async move {
                    let mut stream = target.open().await.unwrap();
                    stream.write_all(&[HELLO, &[caller]].concat()).await.unwrap();
                    let mut got = [0; BANNER.len()];
                    soon("the banner", stream.read_exact(&mut got)).await.unwrap();
                    assert_eq!(got, BANNER);
                })
            })
            .collect();
        for caller in callers {
            caller.await.unwrap();
        }
        // The next connection can wait before the last caller came.
        let (taken, dialed) = (told.count(event::TAKEN), told.count(event::DIALED));
        assert!(taken >= round && taken + dialed == 4 * round, "{taken} and {dialed} in round {round}");
        assert_eq!(host.logins(), 4 * round, "each caller has a connection of its own");
    }
}

/// A connection that broke while it waited is given to nobody, and a new one
/// waits in its place.
#[tokio::test]
async fn a_connection_that_broke_is_replaced() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("broke"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let road = Road::to(served.at).await;
    let (target, told) = client(&dir, road.at);
    let _held = target.hold();
    told.until(event::WAITING, 1).await;
    road.cut();
    told.until(event::LOST, 1).await;
    login(&mut target.open().await.unwrap()).await;
    assert_eq!((told.count(event::TAKEN), told.count(event::DIALED)), (0, 1), "{}", told.text());
    told.until(event::WAITING, 2).await;
    login(&mut target.open().await.unwrap()).await;
    assert_eq!(told.count(event::TAKEN), 1);
}

/// The server sends a ping each half second here. A road that carries nothing
/// more shows no end, only the silence.
#[tokio::test]
async fn a_silent_connection_is_given_to_nobody() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("silent"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let road = Road::to(served.at).await;
    let (target, told) = client(&dir, road.at);
    let target =
        timed(target, Times { ahead: Ahead { silent: Duration::from_secs(3), ..Ahead::default() }, prove: None });
    let _held = target.hold();
    told.until(event::WAITING, 1).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(told.count(event::LOST), 0, "the pings are a sign of life: {}", told.text());
    road.stop();
    told.until(event::LOST, 1).await;
    assert!(told.text().contains("silent for 3 s") && target.0.taken().is_none(), "{}", told.text());
}

/// The host slept: the clocks tell it to the task within a second, and to a
/// caller that comes first.
#[tokio::test]
async fn a_connection_from_before_a_sleep_is_given_to_nobody() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("sleep"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (target, told) = client(&dir, served.at);
    let _held = target.hold();
    told.until(event::WAITING, 1).await;
    let now = Reading::now();
    let minute = Duration::from_secs(60);
    let before = match now.slept {
        // A count of a minute less than now, where the host has one so long.
        Some(slept) => Reading { slept: Some(slept.saturating_sub(minute)), at: now.at - minute, ..now },
        None => Reading { wall: SystemTime::now() - minute, ..now },
    };
    target.0.place.lock().as_mut().unwrap().wake = Wake::new(before);
    assert!(target.0.taken().is_none(), "a connection from before the sleep");
    told.until(event::LOST, 1).await;
    assert!(told.text().contains("slept"), "{}", told.text());
    told.until(event::WAITING, 2).await;
    assert!(target.0.taken().is_some());
}

/// The server ends each connection that waits after its time. A new one takes
/// the place before that, and the old one is closed.
#[tokio::test]
async fn a_connection_is_renewed_before_the_server_ends_it() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("renew"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (target, told) = client(&dir, served.at);
    let target =
        timed(target, Times { ahead: Ahead { renew: Duration::from_millis(300), ..Ahead::default() }, prove: None });
    let _held = target.hold();
    told.until(event::RENEWED, 3).await;
    until("one connection ahead", || served.portal.status().ahead == 1).await;
    assert_eq!((told.count(event::WAITING), told.count(event::LOST)), (1, 0), "{}", told.text());
    login(&mut target.open().await.unwrap()).await;
    assert_eq!(told.count(event::TAKEN), 1);
}

/// A server that dials at the upgrade: no connection may wait on it, as it
/// would hold a login of the target.
#[tokio::test]
async fn nothing_waits_at_a_server_that_dials_at_once() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("not-lazy"), Host::new().await);
    let served = Served::new(pod_portal::Settings { max_ahead: 0, ..settings(host.at) }).await;
    let (target, told) = client(&dir, served.at);
    let mut held = target.hold();
    let ended = soon("the end", held.ended()).await;
    assert_eq!((ended.word(), ended.exit_code()), ("not_ahead", 78), "{ended}");
    until("no connection", || served.portal.status().open == 0).await;
    assert_eq!(told.count(event::WAITING), 0);
}

/// A caller can drop one and ask for the next at once.
#[tokio::test]
async fn a_target_keeps_one_connection_ahead() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("once"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (target, told) = client(&dir, served.at);
    let first = target.hold();
    told.until(event::WAITING, 1).await;
    let _second = target.clone().hold();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!((served.portal.status().ahead, told.count(event::WAITING)), (1, 1), "two wait");
    drop(first);
    told.until(event::WAITING, 2).await;
    until("one connection ahead", || served.portal.status().ahead == 1).await;
    login(&mut target.open().await.unwrap()).await;
    assert_eq!(told.count(event::TAKEN), 1);
}
/// Something changed for the user: the connection that waits can be one of the
/// sign-in before, so nobody gets it, and a new one comes.
#[tokio::test]
async fn a_connection_from_before_a_change_is_given_to_nobody() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("changed"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (target, told) = client(&dir, served.at);
    let _held = target.hold();
    told.until(event::WAITING, 1).await;
    target.0.config.changed();
    assert!(target.0.taken().is_none(), "a connection of the sign-in before");
    told.until(event::LOST, 1).await;
    told.until(event::WAITING, 2).await;
    until("one connection ahead", || served.portal.status().ahead == 1).await;
    assert!(target.0.taken().is_some());
}

/// A server that asks for a wait with no end does not stop the dials.
#[test]
fn a_wait_of_the_server_has_a_bound() {
    let e = Error::lost("busy").waiting(Duration::from_secs(u64::MAX));
    assert_eq!(pause(1, &e), WAIT_MOST);
    assert!(pause(1, &Error::lost("x")) < Duration::from_secs(2));
}

/// The proof: the command of the config, run again while a connection waits.
#[cfg(unix)]
mod proof {
    use super::*;
    use crate::Target;
    use crate::testing::{TOKEN, Told, of};

    /// A client whose command writes a line into `runs` for each run, and does
    /// what the file `proof` says when the run is for a proof.
    fn proving(dir: &Dir, at: std::net::SocketAddr, prove: Duration) -> (Target, Told) {
        dir.file("proof", "exit 0");
        let script = format!(
            r#"echo $POD_DIAL_FOR >> runs
            [ $POD_DIAL_FOR = proof ] && . ./proof
            echo '{{"headers": {{"X-Token": "{TOKEN}"}}}}'"#
        );
        let script = serde_json::to_string(&script).unwrap();
        let run = format!(r#"{{"run": ["/bin/sh", "-c", {script}], "headers": ["X-Token"], "proof_seconds": 60}}"#);
        let (target, told) = of(dir, &format!(r#"{{"url": "ws://{at}/ws", "command": {run}}}"#));
        assert_eq!(target.0.place.times.prove, Some(Duration::from_secs(60)), "the time of the config");
        (timed(target, Times { ahead: Ahead::default(), prove: Some(prove) }), told)
    }

    fn runs(dir: &Dir) -> usize {
        std::fs::read_to_string(dir.0.join("runs")).unwrap_or_default().matches("proof").count()
    }

    /// A proof that fails for good ends the wait, closes the connection and is
    /// the error of the caller.
    #[tokio::test]
    async fn a_connection_with_no_proof_is_closed() {
        pod_testkit::need_loopback!();
        let (dir, host) = (Dir::new("proof-ends"), Host::new().await);
        let served = Served::new(settings(host.at)).await;
        let (target, told) = proving(&dir, served.at, Duration::from_millis(200));
        let mut held = target.hold();
        until("some proofs", || runs(&dir) >= 3).await;
        assert_eq!((served.portal.status().ahead, told.count(event::WAITING)), (1, 1), "{}", told.text());
        dir.file("proof", "echo 'the account ended' >&2; exit 1");
        let ended = soon("the end", held.ended()).await;
        assert_eq!((ended.word(), ended.exit_code()), ("credentials", 77));
        assert!(ended.to_string().contains("the account ended"), "{ended}");
        until("no connection ahead", || served.portal.status().ahead == 0).await;
        assert!(target.0.taken().is_none());
    }

    /// While the proof fails for now, the connection waits, and nobody gets it
    /// once its last proof is old. The next good proof gives it back.
    #[tokio::test]
    async fn a_connection_with_an_old_proof_is_given_to_nobody() {
        pod_testkit::need_loopback!();
        let (dir, host) = (Dir::new("proof-old"), Host::new().await);
        let served = Served::new(settings(host.at)).await;
        let prove = Duration::from_millis(700);
        let (target, told) = proving(&dir, served.at, prove);
        let _held = target.hold();
        told.until(event::WAITING, 1).await;
        dir.file("proof", "exit 75");
        told.until(event::FAILED, 1).await;
        until("an old proof", || {
            target.0.place.lock().as_ref().is_some_and(|waiting| waiting.proved.elapsed() > 2 * prove)
        })
        .await;
        login(&mut target.open().await.unwrap()).await;
        assert_eq!((told.count(event::TAKEN), told.count(event::DIALED)), (0, 1), "{}", told.text());
        assert_eq!(served.portal.status().ahead, 1, "it still waits");
        dir.file("proof", "exit 0");
        until("a new proof", || target.0.place.lock().as_ref().is_some_and(|waiting| waiting.proved.elapsed() < prove))
            .await;
        login(&mut target.open().await.unwrap()).await;
        assert_eq!((told.count(event::TAKEN), told.count(event::WAITING) >= 1), (1, true));
    }

    /// The command says "signed out" to one target: the connection of another one
    /// of the same config is closed at once, long before its next proof.
    #[tokio::test]
    async fn signed_out_ends_the_wait_of_each_target() {
        pod_testkit::need_loopback!();
        let (dir, host) = (Dir::new("proof-out"), Host::new().await);
        let served = Served::new(settings(host.at)).await;
        let (target, told) = proving(&dir, served.at, Duration::from_secs(3600));
        let mut held = target.hold();
        told.until(event::WAITING, 1).await;
        dir.file("proof", "exit 77");
        let other = Target::new(target.0.config.clone(), "vm", crate::testing::route().0).unwrap();
        let runs = other.0.config.runs.as_ref().unwrap();
        let e = runs.prove(Duration::ZERO, &other.0.route.variables).await.unwrap_err();
        assert!(e.signed_out(), "{e}");
        assert!(target.0.taken().is_none(), "a connection of a user who is signed out");
        let ended = soon("the end", held.ended()).await;
        assert_eq!((ended.word(), ended.exit_code()), ("signed_out", 77));
        until("no connection ahead", || served.portal.status().ahead == 0).await;
    }
}
