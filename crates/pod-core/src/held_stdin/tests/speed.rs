use super::{Settings, pipe};
use std::io::{Read, Write};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

#[cfg(target_os = "linux")]
fn pin(cpu: usize) {
    // Pin only this benchmark thread.
    let mut mask = unsafe { std::mem::zeroed::<libc::cpu_set_t>() };
    unsafe { libc::CPU_SET(cpu, &mut mask) };
    assert_eq!(unsafe { libc::sched_setaffinity(0, size_of_val(&mask), &mask) }, 0);
}

#[cfg(target_os = "linux")]
fn reader_and_writer() -> (usize, usize) {
    let mut mask = unsafe { std::mem::zeroed::<libc::cpu_set_t>() };
    assert_eq!(unsafe { libc::sched_getaffinity(0, size_of_val(&mask), &mut mask) }, 0);
    let mut allowed = (0..libc::CPU_SETSIZE as usize).filter(|&cpu| unsafe { libc::CPU_ISSET(cpu, &mask) });
    let reader = allowed.next().unwrap();
    (reader, allowed.next().unwrap_or(reader))
}

#[tokio::test]
#[ignore = "reads ten GiB in five pairs"]
async fn throughput() {
    const GIB: usize = 1 << 30;
    #[cfg(target_os = "linux")]
    let writer_cpu = {
        let (reader, writer) = reader_and_writer();
        pin(reader);
        writer
    };
    let mut block = vec![0u8; 64 * 1024];
    for run in 1..=5 {
        for preview in [false, true] {
            let (mut held, mut plain, mut writer) = pipe(Settings::default());
            writer.write_all(&[1]).unwrap();
            if preview {
                assert_eq!(held.read_u8().await.unwrap(), 1);
                let future = held.read(&mut block);
                let size = size_of_val(&future);
                assert!(size < 128);
                assert!(tokio::time::timeout(Duration::from_millis(100), future).await.is_err());
                println!(
                    "preview wakes in 100 ms: {}; read future: {size} bytes; reader: {} bytes",
                    held.preview_wakeups(),
                    size_of_val(&held)
                );
                held.said_yes().unwrap();
            } else {
                plain.read_exact(&mut [0]).unwrap();
            }
            let wakes = held.preview_wakeups();
            let start = Instant::now();
            let thread = std::thread::spawn(move || {
                #[cfg(target_os = "linux")]
                pin(writer_cpu);
                let bytes = vec![0x5a; 64 * 1024];
                for _ in 0..GIB / bytes.len() {
                    writer.write_all(&bytes).unwrap();
                }
            });
            let mut total = 0;
            loop {
                let n = if preview { held.read(&mut block).await.unwrap() } else { plain.read(&mut block).unwrap() };
                if n == 0 {
                    break;
                }
                total += n;
            }
            let seconds = start.elapsed().as_secs_f64();
            thread.join().unwrap();
            assert_eq!(total, GIB);
            assert_eq!(wakes, held.preview_wakeups());
            println!("run {run} {} {seconds:.6} s {:.3} GiB/s", if preview { "held" } else { "plain" }, 1.0 / seconds);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "compares four local readers"]
fn compare() {
    use std::process::Command;
    let (reader_cpu, writer_cpu) = reader_and_writer();
    for run in 1..=5 {
        for method in ["blocking", "tokio", "asyncfd", "held"] {
            let (reader, mut writer) = std::io::pipe().unwrap();
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "held_stdin::tests::speed::reader", "--nocapture"])
                .env("PIPE_READER", method)
                .env("PIPE_CPU", reader_cpu.to_string())
                .stdin(reader)
                .spawn()
                .unwrap();
            println!("round {run}");
            let sender = std::thread::spawn(move || {
                pin(writer_cpu);
                writer.write_all(&[1]).unwrap();
                let block = [0x5a; 65536];
                for _ in 0..16384 {
                    writer.write_all(&block).unwrap();
                }
            });
            assert!(child.wait_with_output().unwrap().status.success());
            sender.join().unwrap();
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "child of compare"]
fn reader() {
    use std::os::fd::{AsFd, AsRawFd};
    use tokio::io::unix::AsyncFd;
    let Ok(method) = std::env::var("PIPE_READER") else { return };
    pin(std::env::var("PIPE_CPU").unwrap().parse().unwrap());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let file = std::fs::File::from(std::io::stdin().as_fd().try_clone_to_owned().unwrap());
        let mut file = &file;
        let mut stdin = tokio::io::stdin();
        let mut held = super::HeldStdin::open(Settings::default()).unwrap();
        if method == "held" {
            assert_eq!(held.read_u8().await.unwrap(), 1);
            held.said_yes().unwrap();
        } else {
            file.read_exact(&mut [0]).unwrap();
        }
        let fd = (method == "asyncfd").then(|| {
            assert_eq!(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) }, 0);
            unsafe { AsyncFd::register_with_interest(file.try_clone().unwrap(), tokio::io::Interest::READABLE) }
                .unwrap()
        });
        let mut block = [0; 65536];
        let start = Instant::now();
        let mut total = 0;
        let mut calls = 0;
        loop {
            let n = match method.as_str() {
                "held" => held.read(&mut block).await.unwrap(),
                "tokio" => stdin.read(&mut block).await.unwrap(),
                "asyncfd" => fd
                    .as_ref()
                    .unwrap()
                    .async_io(tokio::io::Interest::READABLE, |mut f| f.read(&mut block))
                    .await
                    .unwrap(),
                _ => file.read(&mut block).unwrap(),
            };
            if n == 0 {
                break;
            }
            total += n;
            calls += 1;
        }
        assert_eq!(total, 1 << 30);
        println!("sample {method} {:.4} GiB/s {calls} reads", 1.0 / start.elapsed().as_secs_f64());
    });
}
