# The bytes of a session on stdin and stdout

This page is the promise of a program that carries one session to a node on its
standard input and output, over a relay. `podportal connect` keeps it. Each
other program of PodUtils that does the same keeps it too: an operator of
`podssh`, and `relay connect` of `podnet`. The resumable layer
(`docs/wire.md`, section 5) must be on, as it is by default.

## What the bytes do

1. The bytes of the input reach the target in order, with no gap and no byte
   two times. The same is true for the bytes of the target on the output. It
   holds while both programs live and each loss of the link is shorter than the
   deadline.
2. The deadline is the smaller one of the two ends: 600 s by default. The node
   sets its own with `podportal node --keep TIME`.
3. The end of the input reaches the target after its last byte. The output goes
   on until the target ends its own bytes.
4. A lost link costs a pause. The bytes that wait have a bound of 6 MiB for each
   direction. Then the program does not read its input, so the program before it
   waits.
5. A new process does not take over the session of an old one: the secret of a
   session is in memory alone. When one of the two programs dies, the session is
   lost.
6. A stop of the pair, a revoke of its label and the end of the pair are final.
   No link comes after them.

## What the exit code says

| Exit code | Meaning | Did a byte move? |
| --- | --- | --- |
| 0 | the session ended by the target, or by both ends | yes, or there was none |
| 64 | the command line is wrong | no |
| 66 | a file that the user named is not there | no |
| 69 | the relay, or the way to it, is not available | no |
| 75 | no node is there, or it has no room: try again later | no |
| 77 | the pair ended, or the relay refused its token | no |
| 78 | the pair, the proxy or the trust cannot be used as it is set | no |
| 74 | the session failed after its first byte | yes |

* Each code but 0 and 74 is a promise: the program read no byte of its input and
  wrote none to its output. The caller can take another way with the same
  streams. Another code of the program's own table, such as 70 or 76, has the
  same promise.
* After the first byte moved, in one direction or the other, each failure is 74.
  A part of the bytes can have arrived, and the caller cannot know how many. It
  starts again only what it can repeat.
* 0 does not say that the program behind the target used the bytes. That is the
  work of the protocol above: SSH does it.
* A client of SSH writes its first line at once. A target that refuses after the
  session began thus gives 74, with the reason of the node on the error output.

A signal to stop (SIGHUP, SIGTERM, SIGINT) is the end of the input: the node
hears the end of the session, and its place is free. An SSH client sends one to
its ProxyCommand. A program that is killed cannot say this: the node then keeps
the session until its deadline.

A program that keeps this promise must not read ahead. A blocked read can take
bytes in the moment in which the session fails, and nobody has them then.
`podportal connect` waits until the input has bytes, and takes them under a lock
that the end of the session takes too.