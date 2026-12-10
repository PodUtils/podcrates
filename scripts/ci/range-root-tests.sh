#!/bin/sh
# The tests of pod-confine, pod-enter, pod-rootfs, pod-hostprobe and pod-lab
# as root of a user namespace that maps a range of ids (T-3352): the class
# of an Incus or LXD system container, the host of podvm's users (T-2997,
# T-2998, T-3350, T-3351).
#
#   sh scripts/ci/range-root-tests.sh build LIST
#   sh scripts/ci/range-root-tests.sh run CLASS LIST
#   sh scripts/ci/range-root-tests.sh unshare LIST
#
# build: build the test binaries and write LIST, one line "DIR EXE" for
# each binary (DIR is the directory of its crate). A test reads files by
# the absolute path of its crate (env!("CARGO_MANIFEST_DIR")) and the
# binary podlab (env!("CARGO_BIN_EXE_podlab")): a container gets the
# checkout and these files at the same paths.
#
# run: as uid 0, run each binary from its DIR with --nocapture. CLASS is
# incus or unshare. A binary that fails or does not end in its limit fails
# the run. A skip line (`skipping` or `SKIP:` at the start of a line) fails
# the run, except a line that scripts/ci/range-root-skips.txt allows for
# CLASS: there the kernel of the class cannot give the case.
#
# unshare: as root of the initial user namespace, run `run unshare LIST`
# as uid 0 of a new user namespace that maps the ids 0 to 65535 to the ids
# 100000 to 165535 (newuidmap and newgidmap of the package uidmap), with
# its own mount, PID and network namespaces and proc: the fallback of a
# host with no Incus. The checkout gets the owner 100000, and each
# directory above it the search bit for others, so that the root of the
# range reads it. The fallback is not the class of Incus: no seccomp
# filter of the host answers mknod(2) (C1759), the mounts are a locked
# copy of the host's, and the proc of the PID namespace stacks on the
# host's proc (T-4560).
set -eu
cd "$(dirname "$0")/../.." || exit 71
root=$PWD
crates="pod-confine pod-enter pod-rootfs pod-hostprobe pod-lab"
usage() { echo "usage: range-root-tests.sh build LIST | run CLASS LIST | unshare LIST" >&2; exit 2; }
[ "$#" -ge 2 ] || usage

case $1 in
build)
    list=$2
    set --
    for c in $crates; do set -- "$@" -p "$c"; done
    json=$(mktemp)
    cargo test --locked "$@" --all-features --no-run --message-format=json > "$json"
    python3 -I -c 'import json, sys
for line in open(sys.argv[1]):
    m = json.loads(line) if line.startswith("{") else {}
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
        print(m["manifest_path"].rsplit("/", 1)[0], m["executable"])' "$json" > "$list"
    rm -f "$json"
    echo "range-root-tests: $(wc -l < "$list") test binaries"
    ;;
run)
    [ "$#" = 3 ] || usage
    class=$2
    list=$3
    [ "$(id -u)" = 0 ] || { echo "range-root-tests: run needs uid 0" >&2; exit 1; }
    echo "range-root-tests: class $class, uid_map: $(tr -s ' ' < /proc/self/uid_map)"
    grep '^Seccomp' /proc/self/status
    allowed=$(mktemp)
    out=$(mktemp)
    trap 'rm -f "$allowed" "$out"' EXIT
    awk -v c="$class" '!/^#/ && NF && ($1 == c || $1 == "both") { sub(/^[^ \t]+[ \t]+/, ""); print }' \
        scripts/ci/range-root-skips.txt > "$allowed"
    rc=0
    while read -r dir exe; do
        name="${dir##*/} ${exe##*/}"
        echo "== $name"
        code=0
        (cd "$dir" && sh "$root/scripts/ci/limit.sh" "${RANGE_TEST_LIMIT:-900}" "$exe" --nocapture) > "$out" 2>&1 ||
            code=$?
        cat "$out"
        if [ "$code" != 0 ]; then
            echo "range-root-tests: $name failed with $code" >&2
            rc=1
        fi
        skips=$(grep -e '^skipping' -e '^SKIP:' "$out" || true)
        [ -n "$skips" ] || continue
        bad=$(printf '%s\n' "$skips" | grep -v -E -f "$allowed" || true)
        printf '%s\n' "$skips" | sed "s/^/range-root-tests: skip of $name: /"
        if [ -n "$bad" ]; then
            printf '%s\n' "$bad" | sed "s/^/range-root-tests: a skip that the class $class must not give: /" >&2
            rc=1
        fi
    done < "$list"
    exit $rc
    ;;
unshare)
    list=$2
    [ "$(id -u)" = 0 ] && grep -q '^ *0 *0 *4294967295$' /proc/self/uid_map ||
        { echo "range-root-tests: unshare needs root of the initial user namespace" >&2; exit 1; }
    # The search bit for others on each directory above DIR.
    reach() {
        d=$1
        while [ "$d" != / ]; do
            d=$(dirname "$d")
            chmod o+x "$d"
        done
    }
    chown -R 100000:100000 "$root"
    reach "$root"
    # The test binaries, and the binaries of the profile beside deps/
    # (podlab), where the target is not in the checkout.
    while read -r dir exe; do
        prof=$(dirname "$(dirname "$exe")")
        chown 100000:100000 "$exe" "$prof" "$prof"/*
        reach "$prof"
    done < "$list"
    # unshare writes a map of a range with newuidmap and newgidmap, which
    # take the range of root from /etc/subuid and /etc/subgid.
    command -v newuidmap > /dev/null || { echo "range-root-tests: no newuidmap (the package uidmap)" >&2; exit 1; }
    for f in /etc/subuid /etc/subgid; do
        grep -q '^root:100000:65536$' "$f" 2> /dev/null || echo root:100000:65536 >> "$f"
    done
    home=$(mktemp -d)
    chown 100000:100000 "$home" "$list"
    exec env HOME="$home" unshare --user --map-users=0:100000:65536 --map-groups=0:100000:65536 \
        --setuid 0 --setgid 0 --mount --pid --net --fork --mount-proc \
        sh -c 'ip link set lo up && exec sh "$0" run unshare "$1"' "$root/scripts/ci/range-root-tests.sh" "$list"
    ;;
*) usage ;;
esac
