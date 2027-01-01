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
    let result = HeldStdin::run(Settings::default(), async |input| {
        exchange(input, verdict, count).await.map_err(|e| Class::of_io(e.kind()))?
    })
    .await;
    Ok(result.map_or_else(Class::exit_code, |()| 0))
}

async fn exchange(input: &mut HeldStdin, verdict: String, count: usize) -> io::Result<Result<(), Class>> {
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
    let cause = match tokio::time::timeout(Duration::from_secs(2), near.read_u8()).await {
        Ok(Ok(1)) => None,
        Ok(Ok(_)) => Some(Class::Unavailable),
        Ok(Err(e)) => Some(Class::of_io(e.kind())),
        Err(_) => Some(Class::Timeout),
    };
    if let Some(cause) = cause {
        return Ok(Err(cause));
    }
    input.said_yes()?;
    write_stdout(input, &peer.await??)?;
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let n = input.read(&mut buffer).await?;
        if n == 0 {
            return Ok(Ok(()));
        }
        write_stdout(input, &buffer[..n])?;
    }
}

fn write_stdout(input: &mut HeldStdin, mut data: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    while !data.is_empty() {
        let n = out.write(data)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        input.wrote(n);
        data = &data[n..];
    }
    out.flush()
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

fn retry(verdict: &str, count: usize, terminate: bool) {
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
    if terminate {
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
    if !terminate {
        let expected = if verdict == "no" { 69 } else { 75 };
        assert_eq!(out.status.code(), Some(expected), "{}", String::from_utf8_lossy(&out.stderr));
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
                .unwrap_or_else(|e| Class::of_io(e.kind()).exit_code())
        });
        std::process::exit(code.into());
    }
    #[cfg(target_os = "linux")]
    {
        if args.get(1).is_some_and(|arg| linux::child(arg)) {
            return;
        }
        if let Some(mode @ ("eof-yes" | "forgot")) = args.get(1).map(String::as_str) {
            std::process::exit(linux::eof_child(mode, args[2].parse().unwrap()));
        }
        linux::check();
        linux::eof_processes();
    }
    retry("no", 0, false);
    #[cfg(any(target_os = "linux", windows))]
    {
        retry("no", 1, false);
        retry("no", 1024, false);
        retry("yes", 15, false);
        retry("nothing", 1, false);
    }
    #[cfg(target_os = "linux")]
    retry("nothing", 1, true);
}
