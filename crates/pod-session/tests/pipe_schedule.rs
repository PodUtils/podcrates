//! The pipe of `pod_session::pipe` against the duplex stream of Tokio: the same
//! random schedule of reads, writes, closes, drops and tasks gives the same
//! results, and each wake that a live task needs.

use std::io::{ErrorKind, IoSlice};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

struct Signal(usize, Arc<AtomicUsize>);
impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.1.fetch_or(1 << self.0, Ordering::Relaxed);
    }
}
#[derive(Debug, PartialEq)]
enum ResultOf {
    Pending,
    Error(ErrorKind),
    Bytes(Vec<u8>),
    Count(usize),
    Dropped,
}

fn run<T: AsyncRead + AsyncWrite + Unpin>(pair: (T, T), mut seed: u64) -> Vec<(ResultOf, usize)> {
    let mut ends = [Some(pair.0), Some(pair.1)];
    let wakes = Arc::new(AtomicUsize::new(0));
    let tasks: Vec<_> = (0..8).map(|id| Waker::from(Arc::new(Signal(id, wakes.clone())))).collect();
    let mut trace = Vec::new();
    let mut retired_tasks = 0;
    for step in 0..180 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let side = seed as usize & 1;
        let Some(end) = ends[side].as_mut() else { continue };
        let mut end = Pin::new(end);
        let op = (seed >> 1) % 7;
        let n = ((seed >> 5) % 14) as usize;
        let data = [step as u8; 16];
        let read = op <= 2;
        let task = 4 * side + 2 * usize::from(!read) + ((seed >> 10) as usize % 2);
        let mut cx = Context::from_waker(&tasks[task]);
        let result = if step > 148 && op == 6 {
            retired_tasks |= 15 << (4 * side);
            drop(ends[side].take());
            ResultOf::Dropped
        } else if step > 115 && op == 6 {
            // A caller must cancel its pending write to poll shutdown.
            retired_tasks |= 12 << (4 * side);
            match end.poll_shutdown(&mut cx) {
                Poll::Ready(Ok(())) => ResultOf::Count(0),
                other => panic!("{other:?}"),
            }
        } else if op <= 2 {
            let mut bytes = [0; 16];
            let mut buf = ReadBuf::new(&mut bytes[..n]);
            match end.as_mut().poll_read(&mut cx, &mut buf) {
                Poll::Ready(Ok(())) => ResultOf::Bytes(buf.filled().to_vec()),
                Poll::Ready(Err(e)) => ResultOf::Error(e.kind()),
                Poll::Pending => ResultOf::Pending,
            }
        } else {
            let result = if op.is_multiple_of(2) {
                end.poll_write(&mut cx, &data[..n])
            } else {
                let (first, last) = data[..n].split_at(n / 2);
                end.poll_write_vectored(&mut cx, &[IoSlice::new(first), IoSlice::new(&[]), IoSlice::new(last)])
            };
            match result {
                Poll::Ready(Ok(n)) => ResultOf::Count(n),
                Poll::Ready(Err(e)) => ResultOf::Error(e.kind()),
                Poll::Pending => ResultOf::Pending,
            }
        };
        trace.push((result, wakes.swap(0, Ordering::Relaxed) & !retired_tasks));
    }
    trace
}

#[test]
fn poll_schedules_match_duplex() {
    std::thread::scope(|threads| {
        for worker in 0..8 {
            threads.spawn(move || {
                for seed in 1..=if cfg!(miri) { 1 } else { 128 } {
                    let seed = worker * 128 + seed;
                    for limit in [1, 7, 13, 16] {
                        let reference = run(tokio::io::duplex(limit), seed);
                        let pipe = run(pod_session::pipe::pair(limit), seed);
                        for (step, ((want, wake), (got, signaled))) in reference.iter().zip(&pipe).enumerate() {
                            assert_eq!(want, got, "seed {seed} limit {limit} step {step}");
                            assert_eq!(wake & signaled, *wake, "missed task: seed {seed} limit {limit} step {step}");
                        }
                    }
                }
            });
        }
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn eight_tasks_drain_both_directions() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut jobs = tokio::task::JoinSet::new();
    for stream in 0..2 {
        let (a, b) = pod_session::pipe::pair(8193);
        let (ar, aw) = tokio::io::split(a);
        let (br, bw) = tokio::io::split(b);
        for (dir, (mut read, mut write)) in [(ar, bw), (br, aw)].into_iter().enumerate() {
            let data: Vec<u8> = (0..131072).map(|i| (i * 73 + stream + dir) as u8).collect();
            let want = data.clone();
            jobs.spawn(async move {
                for chunk in data.chunks(8193) {
                    write.write_all(chunk).await.unwrap();
                    tokio::task::yield_now().await;
                }
                write.shutdown().await.unwrap();
            });
            jobs.spawn(async move {
                let mut got = Vec::new();
                let mut buf = [0; 1025];
                loop {
                    let n = read.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    got.extend_from_slice(&buf[..n]);
                    tokio::task::yield_now().await;
                }
                assert!(want == got);
            });
        }
    }
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        while let Some(result) = jobs.join_next().await {
            result.unwrap()
        }
    })
    .await
    .unwrap();
}
