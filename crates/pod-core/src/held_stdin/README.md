Session stdin for a ProxyCommand. Select between an input read and the target's
reply. Send the preview with the opening. Call `said_yes` only when the target
accepts the session. It consumes exactly the prefix returned to the program,
even if the preview buffer contains more. Continue reading the same value.

Return the refusal class from the session. The runner restores held input and
classifies the result. Success requires a completed `said_yes`. Record each successful
stdout write with `wrote(n)`, including short writes. A positive write or an
unrestored read selects `Class::IoErr` (74). Seeing bytes alone preserves the
cause. This describes local I/O. The protocol must separately ensure that a
refused opening has no remote side effects.

| Input | Preview and limits |
| --- | --- |
| Linux byte-stream pipe | Nonblocking `tee` copies the head into a private pipe. The source retains it across refusal, drop and termination. Pipe capacity and buffer slots can limit preview below the byte setting. A full pipe can block the writer until yes. |
| Linux pipe without usable `tee` | An unsupported or permission-denied probe returns `WaitForYes`. A sandbox that kills a process on the syscall cannot return an error. |
| Linux or macOS stream socket | `MSG_PEEK` leaves the head queued. There must be one reader. Datagram sockets wait for yes. |
| macOS pipe | `WaitForYes`. There is no pipe preview. |
| Unix or Windows regular file | `SeekBack`. A preview read advances the shared file cursor. A refusal seeks back to the initial position. Acceptance keeps the current position. A duplicate handle observes the advance and rewind. A changed cursor causes an error. Concurrent reads or seeks, file edits and abrupt termination make rollback unreliable. Use a zero limit when these matter. |
| Unix terminal | `WaitForYes`. The line discipline owns the pending input. |
| Unix `/dev/null` | `Empty`. Immediate EOF. |
| Closed stdin | Opening returns an error without moving a byte. Open before anything can reuse a closed descriptor. |
| Windows anonymous pipe | `PeekNamedPipe` previews the byte stream. No read, synchronous or overlapped, is submitted while held. |
| Windows named pipe | Same preview for a readable byte-type pipe. Message-type and unrecognized handles wait for yes. The caller must have no outstanding reads. With queued bytes the peek alone can hide the writer's close until yes drains them. |
| Windows console | `WaitForYes`. Console input records have no byte-stream preview. After yes, ReadFile uses the console input code page. |

Use `Settings::limit = 0` for `--hold-stdin` or a shared input. A second
reader can consume bytes between the look and the commit. Comparing the
prefix detects some interference. Equal replacement bytes are indistinguishable.
No pipe API can reserve the head for this reader. Leave the writer free to
finish the opening without first having to write more than the pipe can hold.

The time starts on the first preview poll. A byte or time limit parks the
read until a verdict. While a read needs more bytes, a timer checks the pipe
or socket every 10 ms because queued bytes can hide further readiness changes.
A verdict drops the timer. EOF can arrive before the verdict. The program
must still give the verdict, including after forwarding the last byte.

Use a Tokio runtime with I/O and time enabled. On Linux the accepted reader
uses a separate nonblocking pipe descriptor when procfs permits it. A read
smaller than `PIPE_BUF` uses `splice` to preserve the tail of a packet.
When reopen fails, all pipe reads use nonblocking splice. The original file
status flags stay intact. Other accepted handles can need a blocking task.
Await the runner to settle outstanding reads. Windows requests cancellation
before waiting. A device driver can delay completion. Dropping the runner
before completion can bypass classification. File rollback on drop is best effort.

Both callers below use the target channel's verdict. The transport can send
one opening chunk while it waits. Its accepted session driver must report
each successful stdout write with `wrote(n)` before the next await.

```rust,no_run
use pod_core::{Class, held_stdin::{HeldStdin, Settings}};
use std::{future::Future, io};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};

async fn fast_login(
    opening: &mut (impl AsyncWrite + Unpin),
    verdict: impl Future<Output = Result<(), Class>>,
    connected: impl AsyncFnOnce(&mut HeldStdin) -> Result<(), Class>,
) -> Result<(), Class> {
    let cause = |e: io::Error| Class::of_io(e.kind());
    HeldStdin::run(Settings::default(), async |input| {
        let mut prefix = [0; 1024];
        tokio::pin!(verdict);
        tokio::select! {
            biased;
            reply = &mut verdict => reply?,
            count = input.read(&mut prefix) => {
                opening.write_all(&prefix[..count.map_err(cause)?]).await.map_err(cause)?;
                opening.flush().await.map_err(cause)?;
                verdict.await?;
            }
        }
        input.said_yes().map_err(cause)?;
        connected(input).await
    }).await
}

async fn hold_stdin(
    verdict: impl Future<Output = Result<(), Class>>,
    connected: impl AsyncFnOnce(&mut HeldStdin) -> Result<(), Class>,
) -> Result<(), Class> {
    HeldStdin::run(Settings { limit: 0, ..Settings::default() }, async |input| {
        verdict.await?;
        input.said_yes().map_err(|e| Class::of_io(e.kind()))?;
        connected(input).await
    }).await
}
```
