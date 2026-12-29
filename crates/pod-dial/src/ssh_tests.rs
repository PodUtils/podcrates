//! Logins of the `ssh` of the host to a real sshd, through a real `podportal`.

use std::net::SocketAddr;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::net::TcpListener;
use tokio::process::{Child, Command};

use crate::testing::{Dir, Host, Served, Told, client, settings, soon};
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

/// The output of `command` over ssh to `at`, and the time of the login.
async fn ssh(dir: &Dir, at: SocketAddr, command: &str) -> (String, Duration) {
    let start = Instant::now();
    let options = ["BatchMode=yes", "StrictHostKeyChecking=no", "UserKnownHostsFile=/dev/null", "LogLevel=ERROR"];
    let mut ssh = Command::new("ssh");
    ssh.args(["-F", "none", "-p", &at.port().to_string()]).arg("-i").arg(dir.0.join("user"));
    ssh.args(options.iter().flat_map(|option| ["-o", option])).args(["127.0.0.1", command]);
    let done = soon("the login", ssh.stdin(Stdio::null()).kill_on_drop(true).output()).await.unwrap();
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
