//! The far end's `CLOSE` carries why its application ended the session: a
//! read that failed gives `target read failed: ...`, a write that failed
//! gives `write failed: ...`, and a clean end gives no reason
//! (PodUtils/podssh#435). The client's end maps the reason to a failure.

use std::io::{Error, ErrorKind};
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf};

use pod_session::client::{self, Outcome};
use pod_session::{Ask, End, Ended, OsEntropy, Role, Sessions, Settings, far};

const PIPE: usize = 64 * 1024;
const LIMIT: Duration = Duration::from_secs(30);

/// A far application whose read, or write, fails with a reset.
struct Reset {
    read: bool,
    write: bool,
}

impl AsyncRead for Reset {
    fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, _: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        if self.read { Poll::Ready(Err(ErrorKind::ConnectionReset.into())) } else { Poll::Pending }
    }
}

impl AsyncWrite for Reset {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, buf: &[u8]) -> Poll<Result<usize, Error>> {
        if self.write { Poll::Ready(Err(ErrorKind::BrokenPipe.into())) } else { Poll::Ready(Ok(buf.len())) }
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }
}

/// The end of the client's one link when the far end's application is
/// `app`; `send` is what the client's application writes first.
async fn client_end<A>(app: A, send: &'static [u8]) -> End
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (client_link, far_link) = tokio::io::duplex(PIPE);
    let sessions = Mutex::new(Sessions::default());
    let far_side = tokio::spawn(async move {
        let accepted = far::accept(far_link, Role::NODE, Settings::default(), &sessions, &mut OsEntropy).await.unwrap();
        accepted.run(app, &sessions).await
    });
    let client = client::start(client_link, Ask::New, Settings::default(), &mut OsEntropy).await.unwrap();
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    app.write_all(send).await.unwrap();
    let run = tokio::spawn(client.run(app_end));
    let outcome = tokio::time::timeout(LIMIT, run).await.unwrap().unwrap();
    let _ = tokio::time::timeout(LIMIT, far_side).await;
    match outcome {
        Outcome::Layer(Ended { end, .. }) => end,
        other => panic!("not a layer end: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_whose_read_resets_gives_a_close_that_says_so() {
    let end = client_end(Reset { read: true, write: false }, b"").await;
    assert!(matches!(&end, End::Closed(_)), "{end:?}");
    assert_eq!(end.far_failure(), Some("target read failed: connection reset"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_whose_write_fails_gives_a_close_that_says_so() {
    let end = client_end(Reset { read: false, write: true }, b"request").await;
    assert!(matches!(&end, End::Closed(_)), "{end:?}");
    assert_eq!(end.far_failure(), Some("write failed: broken pipe"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clean_end_of_the_target_gives_a_close_with_no_reason() {
    let (target, played): (DuplexStream, DuplexStream) = tokio::io::duplex(PIPE);
    drop(played);
    let end = client_end(target, b"").await;
    assert!(matches!(&end, End::Closed(reason) if reason.is_empty()), "{end:?}");
    assert_eq!(end.far_failure(), None);
}
