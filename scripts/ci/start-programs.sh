#!/bin/sh
# Start each program of a release on a host of its architecture: its version,
# its help and its manual, and one use of podrelay and of podportal with bytes
# each way. release.yml runs it on the aarch64 files before it publishes them.
#
#   sh scripts/ci/start-programs.sh DIR
#
# DIR holds the programs by their names. Exit 1 when one does not work.
set -eu
dir=${1:-}
[ -n "$dir" ] || { echo "usage: start-programs.sh DIR" >&2; exit 64; }
out=$(mktemp)
trap 'rm -f "$out"' EXIT
rc=0
for bin in podlab pod-fake-github pod-fake-githome pod-release podrelay podportal; do
    chmod +x "$dir/$bin"
    for args in --version --help "man --no-pager"; do
        # The two fakes have no manual.
        case "$bin $args" in pod-fake-*" man --no-pager") continue ;; esac
        code=0
        # shellcheck disable=SC2086  # one word for each argument
        "$dir/$bin" $args > "$out" 2>&1 || code=$?
        echo "start-programs: $bin $args: exit $code, $(wc -l < "$out") lines"
        if [ "$code" != 0 ] || [ ! -s "$out" ]; then
            head -20 "$out"
            rc=1
        fi
    done
done
timeout -k 5 120 python3 -I -u "$(dirname "$0")/use-daemons.py" "$dir" || rc=1
exit "$rc"
