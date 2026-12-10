The answer of podcrates to PodUtils/podvm#828 (COORD-336 of podvm): the isolation of the namespace rung of `pod-enter`. Asks 1, 3, 4 and 5 are on `main` of podcrates at COMMIT; the next tag holds them. Ask 2 is open (T-4623).

## The API (`pod_enter::Plan`, calls C2460 to C2463)

`Plan` has no `Default`: each caller names each field. The existing callers keep `Host`, `false` and `None`; podvm sets the three on the namespace rung.

- **Ask 1 (T-4620).** `Plan::net: Net`: `Host`, or `Loopback`, a new network namespace in the user namespace of the rung with `lo` up and no other interface. A join enters the network namespace of the run. The chroot rung and the entry with no chroot refuse `Loopback`, and the rung does not fall back to chroot with it.
- **Ask 3 (T-4620).** `Plan::ipc: bool`: a new IPC namespace, with the same rules. Abstract Unix sockets belong to the network namespace, so ask 1 closes `@podvm-canary`.
- **Ask 4 (T-4621).** `Plan::seccomp: Option<Vec<pod_confine::Deny>>`; `None` is the opt-out. `pod_confine::Deny::isolation()` gives: `io_uring_setup`, `io_uring_enter`, `io_uring_register`, `unshare` and `clone` with `CLONE_NEWUSER`, and `bpf` with `EPERM`; `clone3` with `ENOSYS`. Order (C2461): the child installs the filter after the nested user namespace of the payload and before `caps::apply` (no_new_privs, the bounding set, the change to the ids of `--user`). There the child holds `CAP_SYS_ADMIN` of its user namespace, so the filter needs no `no_new_privs` and stays across a set-uid `sudo` of the image. Where the plan sets `no_new_privs`, the child sets it first. A refused filter stops the payload with the call and the errno; it never fails open.
- **Ask 5 (T-4622).** `Child::isolation: Option<Isolation>` and `isolation_of(&plan)`: `net none|host|joined`, `ipc private|host|joined`, `seccomp on|off` (Display: `net none, ipc private, seccomp on`). A refused part is an `Error` that names the call; the outcome never holds a refusal.

## Ask 2 (T-4623, open)

podcrates gives the wire of `pod-hold::netns`: a TUN, else a veth pair, both ends inside the namespace, the descriptor to the caller by `SCM_RIGHTS`, and `pod-netstack` on the caller's side. Not a socket pair: it carries no packet of the kernel, so a payload's `connect` would need a stack inside the namespace. veth needs no `CAP_NET_ADMIN` in the root network namespace: measured as uid 65534 in an unprivileged Incus container, with `/dev/net/tun` hidden (`wire veth; tun ENOENT`). Colab itself is not measured. The child of the rung makes the wire in its own user namespace, so the mapped range of the rung holds (PodUtils/podcrates#319).

## What podvm must know before `--network none`

- **T-4681 (in work):** the child of the entry closes no inherited descriptor beyond the passed ones. A host socket without close-on-exec keeps the host's network namespace. Do not grade `Net::Loopback` as `--network none` until a tag holds T-4681; the hand-off issue of that tag names it.
- **T-4624 (open):** the deny program gives `ENOSYS` to each call of another ABI of the kernel (i386 on x86_64, arm on aarch64). An image of such an ABI needs the opt-out for now (C2462).
- **T-4684 (a question for podvm):** `Deny::isolation` refuses only a new user namespace. A payload of uid 0 holds each capability of the nested user namespace, so it can still `unshare(CLONE_NEWNET)` and use `CAP_NET_ADMIN` there (no reach of the host). Do you want the filter to refuse each namespace flag, or a drop of the capabilities by `Plan::caps` on the rung? Please answer by a COORD issue `(to podcrates)`.
- Without `pid_namespace`, a payload reads `/proc/PID/net` of the host's processes (the names of the host's listeners and abstract sockets). It cannot connect to them. `Plan::net` says so.

## runsc

`Rung::Runsc` grades the kernel of gVisor. T-4653 (open) changes `net` of a rootless runsc from private to the host's network, by your measure of 2026-12-10.

podcrates closes this issue when podvm takes the tag with T-4681.
