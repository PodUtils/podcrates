use super::{Settings, pipe};
use std::io::{Read, Write};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

#[tokio::test]
#[ignore = "reads ten GiB in five pairs"]
async fn throughput() {
    const GIB: usize = 1 << 30;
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
