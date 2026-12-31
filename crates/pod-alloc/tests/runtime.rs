//! The runtime gives the memory of each worker back when the work pauses.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use tokio::runtime::{Builder, Runtime};

#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;

/// The private memory of this process, in KiB.
fn private() -> usize {
    let text = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    let lines = text.lines().filter(|line| line.starts_with("Private_"));
    lines.map(|line| line.split_whitespace().nth(1).unwrap().parse::<usize>().unwrap()).sum()
}

/// Buffers of 100 KiB, taken by one task and freed by another one.
async fn work() {
    let mut tasks = Vec::new();
    for _ in 0..64 {
        let (give, mut take) = tokio::sync::mpsc::channel(8);
        tasks.push(tokio::spawn(async move {
            for _ in 0..50 {
                give.send(vec![1u8; 100 << 10]).await.unwrap();
            }
        }));
        tasks.push(tokio::spawn(async move { while take.recv().await.is_some() {} }));
    }
    for task in tasks {
        task.await.unwrap();
    }
}

/// Until the memory is under `most` KiB, for 12 s at most. A look at the
/// memory frees a block itself, so a pause of the work fits between two looks.
async fn falls(most: usize) -> bool {
    let start = Instant::now();
    while private() > most && start.elapsed() < Duration::from_secs(12) {
        tokio::time::sleep(Duration::from_millis(2500)).await;
    }
    private() <= most
}

fn four() -> Runtime {
    pod_alloc::runtime(Builder::new_multi_thread().worker_threads(4).enable_all()).unwrap()
}

/// One test, as the memory is of the process: a runtime of threads, two of
/// them side by side, and one of the current thread, on one main thread.
#[test]
fn the_memory_goes_back_and_the_runtime_ends() {
    if pod_alloc::NAME == "system" {
        return;
    }
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("the memory is the one of qemu-user");
        return;
    }
    let most = 12 << 10;
    let one = four();
    one.block_on(async {
        tokio::spawn(work()).await.unwrap();
        assert!(falls(most).await, "one runtime: {} KiB", private());
    });
    let two = four();
    let task = one.spawn(work());
    two.block_on(async {
        tokio::spawn(work()).await.unwrap();
        task.await.unwrap();
        assert!(falls(most).await, "two runtimes: {} KiB", private());
    });
    for runtime in [one, two] {
        let start = Instant::now();
        drop(runtime);
        assert!(start.elapsed() < Duration::from_millis(500), "the end of a runtime: {:?}", start.elapsed());
    }
    pod_alloc::runtime(Builder::new_current_thread().enable_all()).unwrap().block_on(async {
        work().await;
        assert!(falls(most).await, "the current thread: {} KiB", private());
    });
}
