use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test(start_paused = true)]
async fn a_quiet_pipe_releases_storage_and_keeps_unread_bytes() {
    let (mut a, mut b) = pair(65536);
    a.write_all(&vec![7; 65536]).await.unwrap();
    b.read_exact(&mut vec![0; 65535]).await.unwrap();
    b.write_all(&vec![9; 65536]).await.unwrap();
    a.read_exact(&mut vec![0; 65536]).await.unwrap();
    tokio::time::sleep(REST * 2).await;
    assert!(b.input.lock().unwrap().bytes.capacity() <= 4096);
    assert_eq!(a.input.lock().unwrap().bytes.capacity(), 0);
    assert_eq!(b.read_u8().await.unwrap(), 7);
    a.write_all(b"b").await.unwrap();
    assert_eq!(b.read_u8().await.unwrap(), b'b');
}

#[tokio::test]
async fn the_room_limits_vectored_writes_and_the_end_wakes_a_writer() {
    let (mut a, mut b) = pair(4);
    assert_eq!(a.write_vectored(&[IoSlice::new(b"ab"), IoSlice::new(b"cde")]).await.unwrap(), 4);
    let sent = async {
        a.write_all(b"e").await.unwrap();
        a.shutdown().await.unwrap();
        assert_eq!(a.read_u8().await.unwrap(), 7);
    };
    let read = async {
        let mut got = Vec::new();
        b.read_to_end(&mut got).await.unwrap();
        assert_eq!(got, b"abcde");
        b.write_u8(7).await.unwrap();
    };
    tokio::join!(sent, read);

    let (mut a, b) = pair(1);
    a.write_all(b"x").await.unwrap();
    let (result, ()) = tokio::join!(a.write_u8(2), async { drop(b) });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
}

#[test]
fn an_empty_write_keeps_the_reader_asleep() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::Wake;

    struct Reader(AtomicBool);
    impl Wake for Reader {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    let (mut a, mut b) = pair(1);
    let reader = Arc::new(Reader(AtomicBool::new(false)));
    let waker = Waker::from(reader.clone());
    let mut cx = Context::from_waker(&waker);
    assert!(Pin::new(&mut a).poll_read(&mut cx, &mut ReadBuf::new(&mut [0])).is_pending());
    assert!(matches!(Pin::new(&mut b).poll_write(&mut cx, b""), Poll::Ready(Ok(0))));
    assert!(!reader.0.load(Ordering::Relaxed));
    assert!(matches!(Pin::new(&mut b).poll_write(&mut cx, b"x"), Poll::Ready(Ok(1))));
    assert!(reader.0.load(Ordering::Relaxed));
}
