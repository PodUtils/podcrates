#!/bin/sh
# The tests of pod-enter's tests/confine.rs on the rungs with a chroot (the
# chroot sequence, and the namespace rung with its tmpfs on /tmp, T-227,
# and its overlay root, T-486) skip as another user. podvm's acceptance
# test of the overlay root (tests/overlay_root.rs) skips as another user
# and with no static busybox (busybox-static gives /bin/busybox), and so
# does the test of the host name on the namespace rung (tests/hostname.rs,
# T-669), and so does the test of a refused exec on the namespace rung
# (tests/exec_refused.rs, T-1080), and so does the path of host root of the
# locks of the mounts of the namespace rung (tests/locked.rs, T-1560). This
# script builds the test binaries as the user and runs them as root: with
# `sudo -n` on a runner, as it is where the caller is root. Each binary runs
# from a directory of mode 755, so that a test that starts its binary again
# as uid 65534 reaches it. A skip line fails the run, so the check cannot
# pass by a skip. The path of host root of tests/locked.rs starts uid 65534
# in a user namespace: Ubuntu keeps it out with
# kernel.apparmor_restrict_unprivileged_userns=1, as scripts/ci/userns-tests.sh
# says, so the script turns that off first (T-1736). The tests of the qemu
# of tests/userns.rs run as root too: the path of host root of the rung of
# a qemu (T-1732) and its identity map (T-1925) do not run as another user,
# nor does the join by a descriptor of the mount namespace of a run whose
# init is not dumpable (T-2270), the chown and the mknod of the capability
# sets of a plan on the chroot rung (T-2324), the ids of a plan in a
# user namespace of a range of ids (T-2278), and the ids of a join of a run
# of `Plan::userns_range` (T-4500), and each test of the range of host root
# (`root_range`; the writer of the nested maps refuses a dumpable child,
# T-4502). The unit tests of a change of the ids that leaves the process not
# dumpable (T-4501) and of the check of the writer (T-4502) run as root too:
# only root calls `setgroups`. The tests of the isolation (tests/isolate.rs)
# run as root and again as uid 65534 (PodUtils/podvm#828).
#
#   sh scripts/ci/root-enter-confine-tests.sh
set -eu
cd "$(dirname "$0")/../.." || exit 71
as_root() {
    if [ "$(id -u)" = 0 ]; then "$@"; else sudo -n "$@"; fi
}
restrict=/proc/sys/kernel/apparmor_restrict_unprivileged_userns
if [ -f "$restrict" ] && [ "$(cat "$restrict")" != 0 ]; then
    as_root sh -c "echo 0 > $restrict"
fi
bins=$(mktemp -d)
trap 'rm -rf "$bins"' EXIT
chmod 755 "$bins"
for t in confine overlay_root hostname exec_refused locked isolate userns; do
    bin=$(cargo test --locked -p pod-enter --all-features --test "$t" --no-run 2>&1 |
        sed -n "s/.*Executable tests\/$t\.rs (\(.*\))\$/\1/p" | tail -1)
    [ -n "$bin" ] && [ -x "$bin" ] || { echo "root-enter-confine-tests: no test binary of tests/$t.rs" >&2; exit 1; }
    cp "$bin" "$bins/$t"
    chmod 755 "$bins/$t"
    # sudo clears the environment: the busybox of the image goes through env.
    set -- env
    [ -z "${PODVM_T486_BUSYBOX:-}" ] || set -- env "PODVM_T486_BUSYBOX=$PODVM_T486_BUSYBOX"
    [ "$t" != userns ] || set -- "$@" "$bins/$t" qemu mount_namespace caps userns_ids a_setuid_root_file_gives_no_euid_0_in_a_range \
        a_join_of_a_run_in_the_caller_namespace_takes_the_lock root_range --test-threads=1
    [ "$t" = userns ] || set -- "$@" "$bins/$t"
    out=$(as_root "$@" --nocapture 2>&1) || { printf '%s\n' "$out"; exit 1; }
    printf '%s\n' "$out"
    if printf '%s\n' "$out" | grep -q '^skipping\|^SKIP:'; then
        echo "root-enter-confine-tests: a test of tests/$t.rs skipped as root" >&2
        exit 1
    fi
done
lib=$(cargo test --locked -p pod-enter --all-features --lib --no-run 2>&1 |
    sed -n 's/.*Executable unittests src\/lib\.rs (\(.*\))$/\1/p' | tail -1)
[ -n "$lib" ] && [ -x "$lib" ] || { echo "root-enter-confine-tests: no unit test binary of pod-enter" >&2; exit 1; }
cp "$lib" "$bins/lib"
chmod 755 "$bins/lib"
out=$(as_root env "$bins/lib" caps::tests::a_change_of_the_ids_leaves_the_process_not_dumpable \
    ns_lock::tests::the_writer_sees_a_dumpable_child_of_other_ids --exact --nocapture 2>&1) ||
    { printf '%s\n' "$out"; exit 1; }
printf '%s\n' "$out"
if printf '%s\n' "$out" | grep -q '^not seen here' || ! printf '%s\n' "$out" | grep -q '^running 2 tests'; then
    echo "root-enter-confine-tests: a unit test of the ids did not run as root" >&2
    exit 1
fi
