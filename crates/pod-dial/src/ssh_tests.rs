//! Logins of the `ssh` of the host to a real sshd, through a real `podportal`.

use std::net::SocketAddr;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::net::TcpListener;
use tokio::process::{Child, Command};

use crate::testing::{Dir, Host, Road, Served, Told, client, settings, soon};
use crate::{Target, event};

const SSHD: &str = "/usr/sbin/sshd";

/// The programs that a login needs, or why the test is skipped.
fn missing() -> Option<String> {
    let tools = ["ssh", "ssh-keygen"].iter().find_map(|tool| pod_testkit::host::tool(tool).err());
    tools.or_else(|| (!Path::new(SSHD).exists()).then(|| format!("no {SSHD}")))
}

/// An sshd of this user on the loopback, which ends with the value.
async fn sshd(dir: &Dir) -> (Child, SocketAddr) {
    for name in ["host", "user"] {
        let made =
            Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(dir.0.join(name)).status();
        assert!(made.await.unwrap().success());
    }
    std::fs::copy(dir.0.join("user.pub"), dir.0.join("authorized")).unwrap();
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = free.local_addr().unwrap();
    drop(free);
    let file = |leaf: &str| dir.0.join(leaf).display().to_string();
    let config = format!(
        "Port {}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\nPidFile none\nStrictModes no\nUsePAM no\n",
        at.port(),
        file("host"),
        file("authorized")
    );
    std::fs::write(dir.0.join("sshd_config"), config).unwrap();
    let mut start = Command::new(SSHD);
    start.args(["-D", "-e", "-f"]).arg(dir.0.join("sshd_config")).kill_on_drop(true);
    let child = start.stdin(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    soon("the sshd", async {
        while tokio::net::TcpStream::connect(at).await.is_err() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    (child, at)
}

/// A port of the loopback whose connections are streams of `target`.
async fn port(target: Target) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut near, _)) = listener.accept().await {
            let target = target.clone();
            tokio::spawn(async move {
                let Ok(mut far) = target.open().await else { return };
                let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
            });
        }
    });
    at
}

/// `ssh` to `at` for `command`.
fn to(dir: &Dir, at: SocketAddr, command: &str) -> Command {
    let options = ["BatchMode=yes", "StrictHostKeyChecking=no", "UserKnownHostsFile=/dev/null", "LogLevel=ERROR"];
    let mut ssh = Command::new("ssh");
    ssh.args(["-F", "none", "-p", &at.port().to_string()]).arg("-i").arg(dir.0.join("user"));
    ssh.args(options.iter().flat_map(|option| ["-o", option])).args(["127.0.0.1", command]);
    ssh.stdin(Stdio::null()).kill_on_drop(true);
    ssh
}

/// The output of `command` over ssh to `at`, and the time of the login.
async fn ssh(dir: &Dir, at: SocketAddr, command: &str) -> (String, Duration) {
    let start = Instant::now();
    let done = soon("the login", to(dir, at, command).output()).await.unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    (String::from_utf8(done.stdout).unwrap(), start.elapsed())
}

/// A target whose server has the sshd behind it.
async fn login(name: &str) -> (Dir, Child, Served, Target, Told, SocketAddr) {
    let dir = Dir::new(name);
    let (sshd, at) = sshd(&dir).await;
    let served = Served::new(settings(at)).await;
    let (target, told) = client(&dir, served.at);
    let near = port(target.clone()).await;
    (dir, sshd, served, target, told, near)
}

/// Nothing ahead, one ahead, and two logins at one moment.
#[tokio::test]
async fn the_ssh_of_the_host_logs_in() {
    pod_testkit::need_loopback!();
    if let Some(why) = missing() {
        return pod_testkit::host::skip_line(&why);
    }
    let (dir, _sshd, _served, target, told, near) = login("ssh").await;
    assert_eq!(ssh(&dir, near, "echo one").await.0, "one\n");
    assert_eq!((told.count(event::DIALED), told.count(event::TAKEN)), (1, 0));
    let _held = target.hold();
    told.until(event::WAITING, 1).await;
    assert_eq!(ssh(&dir, near, "echo two").await.0, "two\n");
    assert_eq!((told.count(event::DIALED), told.count(event::TAKEN)), (1, 1));
    told.until(event::WAITING, 2).await;
    let both = tokio::join!(ssh(&dir, near, "head -c 3000000 /dev/zero | wc -c"), ssh(&dir, near, "echo four"));
    assert_eq!((both.0.0.trim(), both.1.0.as_str()), ("3000000", "four\n"));
    assert_eq!(told.count(event::DIALED) + told.count(event::TAKEN), 4, "{}", told.text());
}

/// A command that writes all the time, while the line stands still for `silence`: its
/// output is the one of the same command on this host, and it ends with its code.
async fn a_command_goes_on(name: &str, silence: Duration) {
    pod_testkit::need_loopback!();
    if let Some(why) = missing() {
        return pod_testkit::host::skip_line(&why);
    }
    const WRITES: &str = "i=0; while [ $i -lt 400 ]; do seq $i $((i + 20000)); i=$((i + 1)); sleep 0.02; done; exit 7";
    let dir = Dir::new(name);
    let (_sshd, at) = sshd(&dir).await;
    let resume = silence + Duration::from_secs(300);
    let served = Served::new(pod_portal::Settings { resume, ..settings(at) }).await;
    let road = Road::to(served.at).await;
    let (target, told) = client(&dir, road.at);
    let near = port(target).await;
    let mut remote = to(&dir, near, WRITES);
    let remote = tokio::spawn(async move { remote.output().await.unwrap() });
    crate::testing::until("the command writes", || {
        served.portal.status().connections.first().is_some_and(|connection| connection.bytes_out > 1_000_000)
    })
    .await;
    road.stop();
    tokio::time::sleep(silence).await;
    assert!(!remote.is_finished(), "the command ended in the silence: {}", told.text());
    road.open();
    let limit = pod_testkit::host::scaled(Duration::from_secs(120));
    let remote = tokio::time::timeout(limit, remote).await.expect("the command goes on").unwrap();
    assert_eq!(remote.status.code(), Some(7), "{}", String::from_utf8_lossy(&remote.stderr));
    let here = Command::new("sh").args(["-c", WRITES]).output().await.unwrap();
    assert!(remote.stdout == here.stdout, "{} of {} bytes", remote.stdout.len(), here.stdout.len());
    assert!(told.count(event::BACK) >= 1, "{}", told.text());
}

#[tokio::test]
#[ignore = "takes a minute"]
async fn a_command_over_ssh_outlives_a_line_that_stands_still() {
    a_command_goes_on("ssh-still", Duration::from_secs(45)).await;
}

#[tokio::test]
#[ignore = "takes eleven minutes"]
async fn a_command_over_ssh_outlives_ten_minutes_of_silence() {
    a_command_goes_on("ssh-ten", Duration::from_secs(600)).await;
}

/// The time of an open and of `ssh HOST true` on this host, with nothing ahead and
/// with one connection ahead. The opens go to another target: an sshd refuses a
/// client that comes and does not log in.
#[tokio::test]
#[ignore = "a measure: it prints times and asserts nothing"]
async fn measure_a_login() {
    let (dir, _sshd, _served, target, told, near) = login("measure").await;
    let (other, host) = (Dir::new("measure-open"), Host::new().await);
    let echo = Served::new(settings(host.at)).await;
    let (opened, waits) = client(&other, echo.at);
    let shown = |name: &str, mut times: Vec<Duration>| {
        times.sort();
        let (median, last) = (times[times.len() / 2], times[times.len() - 1]);
        println!("{name}: n={} median {median:.2?}, {:.2?} to {last:.2?}", times.len(), times[0]);
    };
    for ahead in [false, true] {
        let held = ahead.then(|| (target.hold(), opened.hold()));
        let (mut opens, mut logins) = (Vec::new(), Vec::new());
        for _ in 0..30 {
            for told in [&told, &waits] {
                if ahead {
                    told.until(event::WAITING, told.count(event::TAKEN) + 1).await;
                }
            }
            logins.push(ssh(&dir, near, "true").await.1);
            let start = Instant::now();
            let mut stream = opened.open().await.unwrap();
            opens.push(start.elapsed());
            crate::testing::login(&mut stream).await;
        }
        shown(&format!("open, ahead {ahead}"), opens);
        shown(&format!("ssh true, ahead {ahead}"), logins);
        drop(held);
    }
}
