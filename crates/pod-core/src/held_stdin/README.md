Session stdin for a ProxyCommand. Select between an input read and the target's
reply. Send the preview with the opening. Call `said_yes` only when the target
accepts the session. It consumes exactly the prefix returned to the program,
even if the preview buffer contains more. Continue reading the same value.

On refusal call `said_no`, then `exit_class(cause).await`. Record each successful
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

Use the async reader on a Tokio runtime with I/O and time enabled. Unix
pipes, terminals and sockets read straight into the caller's buffer after yes.
On Linux a private nonblocking description of the same pipe permits one read
per ready block. If procfs cannot reopen it, the reader checks readiness
before the read. The caller keeps its file status flags. Other
accepted handles use a blocking read on demand. If selection cancels that
read, await `exit_class` to settle its actual count. Windows requests cancellation and waits for
completion. A device driver can delay completion. File preview and rollback
use synchronous file I/O.
Call `said_no` explicitly to receive seek errors. Drop can only try the rewind.

For podssh proxy, pass the target channel verdict. For podportal connect,
pass the verdict of the requested connection. The relay accepting the outer
transport can precede either verdict. This example sends one optional
opening chunk. Map local I/O errors with the same movement record.

```rust,no_run
use pod_core::{Class, held_stdin::{HeldStdin, Settings}};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use std::{future::Future, io};

async fn proxy(
    opening: &mut (impl AsyncWrite + Unpin),
    verdict: impl Future<Output = Result<(), Class>>,
    settings: Settings,
) -> Result<HeldStdin, Class> {
    let cause = |e: io::Error| Class::of_io(e.kind());
    let mut input = HeldStdin::open(settings).map_err(cause)?;
    let mut prefix = [0; 1024];
    tokio::pin!(verdict);
    let answer = async {
        tokio::select! {
            answer = &mut verdict => answer,
            count = input.read(&mut prefix) => {
                opening.write_all(&prefix[..count.map_err(cause)?]).await.map_err(cause)?;
                opening.flush().await.map_err(cause)?;
                verdict.await
            }
        }
    }.await;
    let failure = match answer {
        Ok(()) => match input.said_yes() {
            Ok(()) => return Ok(input),
            Err(error) => cause(error),
        },
        Err(error) => input.said_no().err().map(cause).unwrap_or(error),
    };
    Err(input.exit_class(failure).await)
}
```

Once accepted, keep reading this input. For each stdout write, pass the
returned count to `input.wrote(n)` before the next await. For a session
failure return `input.exit_class(cause).await.exit_code()`.
