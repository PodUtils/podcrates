Session stdin for an SSH ProxyCommand. Read the opening with `AsyncRead`.
Call `said_yes` when the target accepts. Call `said_no` on refusal before
classifying the error. A timeout or full prefix waits for a verdict.
Use a zero limit for `--hold-stdin` or when another reader can intervene.
