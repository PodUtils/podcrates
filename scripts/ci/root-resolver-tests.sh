#!/bin/sh
# The tests of pod-warp that make a network namespace, and look at the
# resolver of the host (T-4570) or at the routes beside a TUN (`ip` of
# iproute2), need root and are ignored for another user.
# This script builds the test binary as the user and runs it as root: with
# `sudo -n` on a runner, as it is where the caller is root. The three tests must
# pass, so the check cannot pass by a run of none.
set -eu
cd "$(dirname "$0")/../.." || exit 71
bin=$(cargo test --locked -p pod-warp --all-features --test resolver_namespace --no-run 2>&1 |
    sed -n 's/.*Executable tests\/resolver_namespace\.rs (\(.*\))$/\1/p' | tail -1)
[ -n "$bin" ] && [ -x "$bin" ] || { echo "root-resolver-tests: no test binary of tests/resolver_namespace.rs" >&2; exit 1; }
root=
[ "$(id -u)" -eq 0 ] || root="sudo -n"
out=$($root "$bin" --ignored 2>&1) || { printf '%s\n' "$out"; exit 1; }
printf '%s\n' "$out"
printf '%s\n' "$out" | grep -q '^test result: ok\. 3 passed' || { echo "root-resolver-tests: the tests did not run" >&2; exit 1; }
