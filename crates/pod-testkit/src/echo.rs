//! The check of a stream to a target that writes a banner, then echoes:
//! the banner, then each byte that the test sent, back within a limit.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// `banner` from `io`, then `sent` back through it, each byte within
/// `limit`. A panic tells which part failed.
pub async fn carries(io: &mut (impl AsyncRead + AsyncWrite + Unpin), banner: &[u8], sent: &[u8], limit: Duration) {
    let mut first = vec![0u8; banner.len()];
    let mut back = vec![0u8; sent.len()];
    let both = async {
        io.read_exact(&mut first).await.expect("the banner");
        io.write_all(sent).await.expect("the write of the bytes");
        io.read_exact(&mut back).await.expect("the echo of the bytes");
    };
    tokio::time::timeout(limit, both).await.expect("the bytes within the limit");
    assert_eq!((first.as_slice(), back.as_slice()), (banner, sent));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `test` on a runtime of one thread with a clock.
    fn run<F: std::future::Future>(test: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(test)
    }

    #[test]
    fn a_banner_then_an_echo_passes() {
        run(async {
            let (mut near, far) = tokio::io::duplex(1024);
            tokio::spawn(async move {
                let (mut read, mut write) = tokio::io::split(far);
                write.write_all(b"HELLO\r\n").await.unwrap();
                let _ = tokio::io::copy(&mut read, &mut write).await;
            });
            carries(&mut near, b"HELLO\r\n", b"the bytes", Duration::from_secs(10)).await;
        });
    }

    #[test]
    #[should_panic(expected = "the bytes within the limit")]
    fn a_target_that_writes_nothing_fails_at_the_limit() {
        run(async {
            let (mut near, _far) = tokio::io::duplex(1024);
            carries(&mut near, b"HELLO\r\n", b"the bytes", Duration::from_millis(50)).await;
        });
    }
}
