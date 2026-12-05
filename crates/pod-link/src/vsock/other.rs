//! A target with no `AF_VSOCK`: each call fails with `Unsupported`.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::VsockAddr;

/// No stream: this system has no vsock.
#[derive(Debug)]
pub enum VsockStream {}

fn none() -> Failure {
    Failure::new(Stage::Connect, Class::Unsupported, "AF_VSOCK is a family of Linux; this system has no vsock")
}

pub(super) fn probe() -> Result<(), Failure> {
    Err(none())
}

pub(super) async fn connect(_addr: VsockAddr, _limit: Duration) -> Result<VsockStream, Failure> {
    Err(none())
}

impl AsyncRead for VsockStream {
    fn poll_read(self: Pin<&mut Self>, _cx: &mut Context<'_>, _buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        match *self {}
    }
}

impl AsyncWrite for VsockStream {
    fn poll_write(self: Pin<&mut Self>, _cx: &mut Context<'_>, _data: &[u8]) -> Poll<io::Result<usize>> {
        match *self {}
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match *self {}
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match *self {}
    }
}
