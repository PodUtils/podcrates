//! The load of a run: numbered lines and bulk bytes, each both ways, with the
//! time of each line and a share of the bytes for each step of the test.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::sync::watch;
use tokio::time::{Instant, sleep};

use super::relays_harness::reverse_harness::pattern;

pub const LINES: usize = 600;
pub const CHUNK: usize = 64 * 1024;
/// 64 MiB each way.
pub const CHUNKS: usize = 1024;
/// The first byte of a session says what it is.
pub const LINE: u8 = b'L';
pub const BULK: u8 = b'B';

/// What a run did so far, and what it may do. Both ends of the test share it.
#[derive(Clone)]
pub struct Load {
    /// When each line came: to the client, and to the node.
    pub came: Arc<[Mutex<Vec<Instant>>; 2]>,
    /// The chunks that each side may send.
    pub may: watch::Sender<usize>,
    /// The chunks that came: to the client, and to the node.
    pub chunks: Arc<[watch::Sender<usize>; 2]>,
    /// The pause between two lines.
    pub every: watch::Sender<Duration>,
}

impl Default for Load {
    fn default() -> Load {
        Load {
            came: Arc::default(),
            may: watch::Sender::new(0),
            chunks: Arc::new([watch::Sender::new(0), watch::Sender::new(0)]),
            every: watch::Sender::new(Duration::from_millis(400)),
        }
    }
}

impl Load {
    /// The node's application of either kind.
    pub async fn serve(self, mut app: DuplexStream) {
        match app.read_u8().await.expect("the kind of the session") {
            LINE => self.lines(app, 1).await,
            _ => self.bulk(app, 1).await,
        }
    }

    /// Lines both ways, as the end `to`: each one once, in its order, and
    /// nothing after the last one.
    pub async fn lines(self, app: DuplexStream, to: usize) {
        let (mut read, mut write) = tokio::io::split(app);
        let send = async {
            for n in 0..LINES {
                let mut every = self.every.subscribe();
                let pause = *every.borrow_and_update();
                tokio::select! {
                    () = sleep(pause) => {}
                    _ = every.changed() => {}
                }
                write.write_all(format!("{n:03}\n").as_bytes()).await.expect("a line goes");
            }
            write.shutdown().await.expect("the end of the lines");
        };
        let take = async {
            for n in 0..LINES {
                let mut line = [0; 4];
                read.read_exact(&mut line).await.expect("a line");
                assert_eq!(line, format!("{n:03}\n").as_bytes(), "each line once, in its order");
                self.came[to].lock().unwrap().push(Instant::now());
            }
            assert_eq!(read.read(&mut [0]).await.expect("the end"), 0, "nothing after the last line");
        };
        tokio::join!(send, take);
    }

    /// The bulk both ways, as the end `to`, equal by its SHA-256.
    pub async fn bulk(self, app: DuplexStream, to: usize) {
        let (mut read, mut write) = tokio::io::split(app);
        let ((), ()) = tokio::join!(self.send(&mut write, to as u32), self.take(&mut read, to));
    }

    async fn send(&self, write: &mut (impl AsyncWrite + Unpin), seed: u32) {
        let mut may = self.may.subscribe();
        for n in 0..CHUNKS {
            may.wait_for(|may| *may > n).await.expect("the test runs");
            // Some 12 MiB in a second, so that a cut meets the bytes on their way.
            sleep(Duration::from_millis(5)).await;
            write.write_all(&chunk(n, seed)).await.expect("a chunk goes");
        }
        write.shutdown().await.expect("the end of the bulk");
    }

    async fn take(&self, read: &mut (impl AsyncRead + Unpin), to: usize) {
        let (mut got, mut want) = (Sha256::new(), Sha256::new());
        let mut buf = vec![0; CHUNK];
        for n in 0..CHUNKS {
            read.read_exact(&mut buf).await.expect("a chunk");
            got.update(&buf);
            want.update(chunk(n, 1 - to as u32));
            self.chunks[to].send_replace(n + 1);
        }
        assert_eq!(read.read(&mut buf).await.expect("the end"), 0, "nothing after the last chunk");
        assert_eq!(got.finalize(), want.finalize(), "the bytes that came are those that went");
    }

    /// Let `chunks` more go each way, and wait until some of them came at both
    /// ends, so that the rest is on its way.
    pub async fn go_on(&self, chunks: usize) {
        let before = *self.may.borrow();
        self.may.send_replace(before + chunks);
        self.took(before + chunks / 8).await;
    }

    /// Until `chunks` came at both ends.
    pub async fn took(&self, chunks: usize) {
        for came in self.chunks.iter() {
            came.subscribe().wait_for(|came| *came >= chunks.min(CHUNKS)).await.expect("the test runs");
        }
    }

    /// Whether chunks that may go did not come yet, at each end.
    pub fn on_its_way(&self) -> bool {
        self.chunks.iter().all(|came| *came.borrow() < *self.may.borrow())
    }

    /// The longest wait for a line from `since` on, at each end.
    pub fn pause(&self, since: Instant) -> Duration {
        let longest = |came: &Mutex<Vec<Instant>>| {
            let (mut last, mut longest) = (since, Duration::ZERO);
            for at in came.lock().unwrap().iter().filter(|at| **at > since) {
                (longest, last) = (longest.max(*at - last), *at);
            }
            longest
        };
        longest(&self.came[0]).max(longest(&self.came[1]))
    }

    /// The lines that came since `since`, at the end where fewer came.
    pub fn since(&self, since: Instant) -> usize {
        let count = |came: &Mutex<Vec<Instant>>| came.lock().unwrap().iter().filter(|at| **at > since).count();
        count(&self.came[0]).min(count(&self.came[1]))
    }
}

/// The chunk `n` of the end `seed`: no two the same.
fn chunk(n: usize, seed: u32) -> Vec<u8> {
    pattern(CHUNK, 4 * n as u32 + 2 * seed + 1)
}
