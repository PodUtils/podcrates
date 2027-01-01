//! Poll the pump at the last records. The application has room for one byte.

use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use pod_session::pump::{self, Carry, Watch};
use pod_session::{Decoder, End, Ended, Link, Record};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn turn(mut pump: Pin<&mut impl Future<Output = Ended>>) -> Poll<Ended> {
    poll_fn(|cx| Poll::Ready(pump.as_mut().poll(cx))).await
}

async fn close_answer(answer: Option<&str>, slow_reader: bool) {
    let (mut app, mut user) = tokio::io::duplex(1);
    let (link, mut far) = tokio::io::duplex(1024);
    let mut carry = Carry::new(Link::new(0, 0));
    let watch = Watch::far_end();
    user.write_all(b"q").await.unwrap();
    user.shutdown().await.unwrap();
    let mut pump = Box::pin(pump::run(&mut app, link, Decoder::new(), &mut carry, &watch));
    assert!(turn(pump.as_mut()).await.is_pending());

    let mut buf = [0; 1024];
    let mut decoder = Decoder::new();
    let count = far.read(&mut buf).await.unwrap();
    decoder.push(&buf[..count]);
    assert_eq!(decoder.next().unwrap(), Some(Record::Data { offset: 0, bytes: b"q".to_vec() }));
    assert!(matches!(decoder.next().unwrap(), Some(Record::Close { .. })));
    let mut last = Record::Data { offset: 0, bytes: b"ab".to_vec() }.to_bytes().unwrap();
    if let Some(reason) = answer {
        last.extend(Record::Close { reason: reason.into() }.to_bytes().unwrap());
    }
    far.write_all(&last).await.unwrap();
    drop(far);
    let first = turn(pump.as_mut()).await;
    if answer.is_none() {
        assert!(matches!(first, Poll::Ready(Ended { end: End::Closing, .. })), "{first:?}");
        return;
    }
    assert!(first.is_pending());
    if slow_reader {
        tokio::time::advance(Duration::from_secs(11)).await;
        let result = turn(pump.as_mut()).await;
        assert!(result.is_pending(), "CLOSE arrived while delivery waited: {result:?}");
    }
    assert_eq!(user.read_u8().await.unwrap(), b'a');
    let end = pump.await;
    assert_eq!(user.read_u8().await.unwrap(), b'b');
    if answer == Some("") {
        assert!(matches!(end.end, End::LocalEnd), "{end:?}");
    } else {
        assert_eq!(end.end.far_failure(), answer, "{end:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_close_already_read_outlives_the_link_timer() {
    for slow_reader in [false, true] {
        close_answer(Some(""), slow_reader).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_target_answers_a_local_close() {
    close_answer(Some("write failed: broken pipe"), false).await;
}

#[tokio::test(start_paused = true)]
async fn eof_without_a_close_leaves_the_link_to_resume() {
    close_answer(None, false).await;
}
