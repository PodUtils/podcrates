# The environment of a shell of a session (docs/hosted-sessions.md). Load
# it in each new shell, from any directory:
#
#   . ./scripts/cloud-env.sh
#
# It puts the tools of scripts/cloud-setup.sh on PATH ($HOME/.local/bin and
# the bin of CARGO_HOME). It limits jobs by CPU and memory and turns off
# incremental data by default. A value that is set already stays.
# shellcheck shell=sh
case ":$PATH:" in
    *":${CARGO_HOME:-$HOME/.cargo}/bin:"*) ;;
    *) PATH=${CARGO_HOME:-$HOME/.cargo}/bin:$PATH ;;
esac
case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) PATH=$HOME/.local/bin:$PATH ;;
esac
if [ -z "${CARGO_BUILD_JOBS:-}" ]; then
    CARGO_BUILD_JOBS=$(
        cpus=$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || echo 1)
        case "$cpus" in '' | *[!0-9]*) cpus=1 ;; esac
        if [ -r /proc/meminfo ]; then
            bytes=$(awk '/^MemAvailable:/ {printf "%.0f", $2 * 1024}' /proc/meminfo)
        else
            bytes=$(sysctl -n hw.memsize 2>/dev/null || :)
        fi
        if [ -r /proc/self/cgroup ]; then
            group=$(awk -F: '$1 == "0" {print $3}' /proc/self/cgroup)
        else
            group=
        fi
        {
            printf '%s\n' "$bytes"
            while [ -n "$group" ] && [ "$group" != / ]; do
                if [ -r "/sys/fs/cgroup$group/memory.max" ]; then
                    head -n 1 "/sys/fs/cgroup$group/memory.max"
                fi
                group=${group%/*}
            done
            for limit in /sys/fs/cgroup/memory.max /sys/fs/cgroup/memory/memory.limit_in_bytes; do
                if [ -r "$limit" ]; then head -n 1 "$limit"; fi
            done
        } | awk -v cpus="$cpus" '
            /^[0-9]+$/ && (!mem || $1 < mem) { mem = $1 }
            END {
                jobs = int(mem / (3 * 1024^3))
                if (jobs > cpus) jobs = cpus
                print (jobs > 0 ? jobs : 1)
            }'
    )
fi
: "${CARGO_INCREMENTAL:=0}"
export PATH CARGO_BUILD_JOBS CARGO_INCREMENTAL
