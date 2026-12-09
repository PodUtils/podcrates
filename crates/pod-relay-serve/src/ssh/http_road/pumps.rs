//! The target of a session of the HTTP road: its bytes read into the
//! session's window down, which bounds them, and the batches up written to
//! it in order, each once; after the last batch, TCP's half-close, which
//! the WebSocket road cannot give. Each write waits for the target, so a
//! slow target fills the window up, and the client's next batch waits. The
//! target may be a link of the resumable layer, whose far end is the road's:
//! the same pumps carry its records.

use std::sync::Arc;

use pod_core::text::io_words;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::Far;
use super::sessions::{self, Session};

/// The bytes asked of the target in each read.
const READ: usize = 64 * 1024;

/// The tasks of `session`'s target, `far`'s two halves, and of its limits.
pub fn start(session: &Arc<Session>, far: Far) {
    let (from, to) = far;
    let writer = tokio::spawn(write_up(session.clone(), to));
    let reader = tokio::spawn(read_down(session.clone(), from));
    tokio::spawn(sessions::watch(session.clone()));
    session.set_tasks(vec![writer.abort_handle(), reader.abort_handle()]);
}

/// What the writer does next.
enum Step {
    Stop,
    Wait,
    Write(Vec<u8>),
    Finish,
}

async fn write_up<W: AsyncWrite + Unpin>(session: Arc<Session>, mut to: W) {
    let cap = session.ssh.limits.bytes;
    loop {
        let notified = session.changed.notified();
        let step = session.with(|st| {
            if st.flow.ended().is_some() {
                Step::Stop
            } else if let Some(batch) = st.up.take() {
                // In number order: the window holds each batch by its number.
                Step::Write(batch)
            } else if st.up.fin() {
                Step::Finish
            } else {
                Step::Wait
            }
        });
        match step {
            Step::Stop => return,
            Step::Wait => notified.await,
            Step::Finish => {
                let _ = to.shutdown().await;
                return;
            }
            Step::Write(batch) => {
                // The cap is the pump's own, as on the forward road.
                let now = session.now_ms();
                let take = session.with(|st| st.flow.charge(batch.len(), cap, now));
                if let Err(e) = to.write_all(&batch[..take]).await {
                    return session.end(1011, format!("write failed: {}", io_words(&e)));
                }
                session.meter.up(take);
                session.with(|st| st.flow.written += 1);
                session.changed.notify_waiters();
                if take < batch.len() {
                    return session.end(1009, "session byte cap");
                }
            }
        }
    }
}

async fn read_down<R: AsyncRead + Unpin>(session: Arc<Session>, mut from: R) {
    let cap = session.ssh.limits.bytes;
    let mut buf = vec![0u8; READ];
    loop {
        // Room first: the target waits while its bytes wait for the client.
        loop {
            let notified = session.changed.notified();
            match session.with(|st| st.flow.room()) {
                None => return,
                Some(true) => break,
                Some(false) => notified.await,
            }
        }
        match from.read(&mut buf).await {
            Ok(0) => {
                session.with(|st| st.flow.target_ended = true);
                session.changed.notify_waiters();
                return;
            }
            Ok(n) => {
                // The client's due, whether or not it fetches them, up to
                // the cap, which ends the session.
                let now = session.now_ms();
                let take = session.with(|st| {
                    let take = st.flow.charge(n, cap, now);
                    st.flow.push_down(&buf[..take]);
                    take
                });
                session.meter.down(take);
                session.changed.notify_waiters();
                if take < n {
                    return session.end(1009, "session byte cap");
                }
            }
            Err(e) => return session.end(1011, format!("target read failed: {}", io_words(&e))),
        }
    }
}
