//! A ProxyCommand and a local peer that accepts, refuses or stays silent.
#[cfg(target_os = "linux")]
mod linux;

use pod_core::Class;
use pod_core::held_stdin::{HeldStdin, Settings};
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn proxy(verdict: String, count: usize) -> io::Result<u8> {
    let mut input = HeldStdin::open(Settings::default())?;
    let (mut near, mut far) = tokio::io::duplex(4096);
    let peer = tokio::spawn(async move {
        let mut opened = vec![0; count];
        far.read_exact(&mut opened).await?;
        if verdict == "nothing" {
            eprintln!("held");
            std::future::pending::<()>().await;
        }
        far.write_u8(u8::from(verdict == "yes")).await?;
        io::Result::Ok(opened)
    });
    let mut first = vec![0; count];
    input.read_exact(&mut first).await?;
    near.write_all(&first).await?;
    if near.read_u8().await? == 0 {
        input.said_no()?;
        return Ok(input.exit_class(Class::Unavailable).await.exit_code());
    }
    input.said_yes()?;
    let mut answer = peer.await??;
    input.read_to_end(&mut answer).await?;
    let mut out = io::stdout().lock();
    while !answer.is_empty() {
        let n = out.write(&answer)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        input.wrote(n);
        answer.drain(..n);
    }
    Ok(0)
}

fn hash(reader: io::PipeReader) -> String {
    #[cfg(target_os = "macos")]
    let mut hash = {
        let mut cmd = Command::new("shasum");
        cmd.args(["-a", "256"]);
        cmd
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut hash = Command::new("sha256sum");
    #[cfg(windows)]
    let mut hash = {
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-Command",
            "(Get-FileHash -Algorithm SHA256 -InputStream ([Console]::OpenStandardInput())).Hash",
        ]);
        cmd
    };
    let out = hash.stdin(reader).output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().split_whitespace().next().unwrap().to_ascii_lowercase()
}

fn retry(verdict: &str, count: usize) {
    let data: Vec<_> = (0u8..=255).cycle().take(1024).collect();
    let (reader, mut writer) = io::pipe().unwrap();
    writer.write_all(&data).unwrap();
    drop(writer);
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["proxy", verdict, &count.to_string()])
        .stdin(reader.try_clone().unwrap())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    #[cfg(unix)]
    let mut child = child;
    #[cfg(unix)]
    if verdict == "nothing" {
        use std::io::BufRead;
        let mut line = String::new();
        io::BufReader::new(child.stderr.take().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), "held");
        assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGTERM) }, 0);
    }
    let out = child.wait_with_output().unwrap();
    if verdict == "yes" {
        assert!(out.status.success(), "{:?}", out.stderr);
        assert_eq!(out.stdout, data);
        return;
    }
    if verdict == "no" {
        assert_eq!(out.status.code(), Some(69), "{}", String::from_utf8_lossy(&out.stderr));
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(out.status.signal(), Some(libc::SIGTERM));
        }
    }
    assert!(out.stdout.is_empty());
    assert_eq!(hash(reader), "785b0751fc2c53dc14a4ce3d800e69ef9ce1009eb327ccf458afe09c242c26c9");
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "proxy") {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let code = runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(15), proxy(args[2].clone(), args[3].parse().unwrap()))
                .await
                .unwrap()
                .unwrap()
        });
        std::process::exit(code.into());
    }
    #[cfg(target_os = "linux")]
    {
        if args.get(1).is_some_and(|arg| linux::child(arg)) {
            return;
        }
        linux::check();
    }
    retry("no", 0);
    #[cfg(any(target_os = "linux", windows))]
    {
        retry("no", 1);
        retry("no", 1024);
        retry("yes", 15);
    }
    #[cfg(target_os = "linux")]
    retry("nothing", 1);
}
