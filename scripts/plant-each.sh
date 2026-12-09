#!/bin/sh
# The planted defects of the checks: each check that the record trusts must
# fail on a defect planted for it (docs/development.md).
#
#   sh scripts/plant-each.sh --list
#   sh scripts/plant-each.sh --apply [ID...]
#   sh scripts/plant-each.sh [--group G] [ID...]
#
# Each plant is scripts/plants/ID.plant, a file of shell assignments:
#
#   ENTRY=T-NNN       the entry whose check it proves
#   GROUP=name        a group of plants (plants.yml runs each group)
#   EXPECT='regex'    what the failed run must print (grep -E), so that a run
#                     that fails for another reason is not a catch
#   RUN='command'     the check; it must exit nonzero on the plant
#   LIMIT=seconds     optional: the time limit of RUN (default 1800)
#   SWITCH=1          optional: RUN plants the defect itself (a change in
#                     the worktree of the plant, or a --plant-*
#                     option of the check); there is no patch
#
# and, unless SWITCH is set, scripts/plants/ID.patch, a diff that `git apply`
# takes. Each plant runs in a git worktree of HEAD under target/plants/,
# never in the tree itself, so a planted defect cannot reach a commit. The
# builds share the target directory target/plant-build. A plant is caught
# when RUN exits nonzero and printed EXPECT; it is MISSED when RUN passed, or
# failed without EXPECT, and STALE when its patch does not apply or when RUN
# ran 0 tests (a cargo filter that matches no test exits 0): each is a
# failure of this script. Commit before a run: a worktree holds HEAD only.
# --apply only checks that each patch applies to the tree, and that the
# test that EXPECT names (`test PATH \.\.\. FAILED`) has its `fn` in a
# Rust file, in seconds, so that a change of a planted file or of its tests
# finds its stale plant before a push.

set -u
cd "$(dirname "$0")/.." || exit 71
root=$(pwd)
dir=scripts/plants
group=
list=0
apply=0
while [ $# -gt 0 ]; do
    case "$1" in
        --group) shift; group=${1:-} ;;
        --list) list=1 ;;
        --apply) apply=1 ;;
        -*) echo "plant-each: unknown option $1" >&2; exit 64 ;;
        *) break ;;
    esac
    shift
done
[ -d "$dir" ] || { echo "plant-each: $dir is missing" >&2; exit 71; }
. ./scripts/cloud-env.sh
CARGO_TARGET_DIR=$root/target/plant-build
export CARGO_TARGET_DIR

read_plant() {
    ENTRY='' GROUP='' EXPECT='' RUN='' LIMIT=1800 SWITCH=''
    # shellcheck disable=SC1090  # each plant file is the repository's own
    . "$root/$dir/$1.plant"
}

ids=
if [ $# -gt 0 ]; then
    ids=$*
else
    for f in "$dir"/*.plant; do
        [ -f "$f" ] || continue
        id=$(basename "$f" .plant)
        if [ -n "$group" ]; then
            g=$(read_plant "$id"; printf '%s' "$GROUP")
            [ "$g" = "$group" ] || continue
        fi
        ids="$ids $id"
    done
fi
[ -n "$ids" ] || { echo "plant-each: no plant to run" >&2; exit 71; }

if [ "$list" -eq 1 ]; then
    for id in $ids; do
        (read_plant "$id"; printf '%-28s %-10s %s\n' "$id" "$GROUP" "$ENTRY")
    done
    exit 0
fi

# The name of the test function that EXPECT names, or nothing where EXPECT
# is not of the form `test PATH \.\.\. FAILED`.
expect_fn() {
    printf '%s\n' "$1" | sed -nE 's/^test ([A-Za-z0-9_:]+) \\\.\\\.\\\. FAILED$/\1/p' | sed 's/.*:://'
}

# Whether the log of a run shows EXPECT. A test that prints with
# --nocapture beside other tests can split `test PATH ... FAILED` over two
# lines, so for such an EXPECT the list of libtest's summary (`failures:`,
# then `    PATH`) is a match too.
shows_expect() {
    grep -Eq "$EXPECT" "$1" && return 0
    path=$(printf '%s\n' "$EXPECT" | sed -nE 's/^test ([A-Za-z0-9_:]+) \\\.\\\.\\\. FAILED$/\1/p')
    [ -n "$path" ] && grep -qxF "    $path" "$1"
}

if [ "$apply" -eq 1 ]; then
    stale=0
    mkdir -p target/plants
    fns=target/plants/fns.txt
    # A test that a change of its file removed leaves its plant to run 0
    # tests, and a cargo filter that matches no test exits 0.
    git grep -hoE '\bfn [A-Za-z0-9_]+' -- '*.rs' | sort -u > "$fns"
    for id in $ids; do
        read_plant "$id"
        if [ -z "$SWITCH" ] && ! git apply --check "$dir/$id.patch" 2> /dev/null; then
            echo "STALE $id: the patch does not apply"
            stale=$((stale + 1))
        fi
        # An EXPECT of a test with two dots never matches libtest's three.
        case $EXPECT in
            'test '*'\.\.\. FAILED') ;;
            'test '*'\.\. FAILED')
                echo "STALE $id: EXPECT has two dots; libtest prints three"
                stale=$((stale + 1))
                ;;
        esac
        name=$(expect_fn "$EXPECT")
        if [ -n "$name" ] && ! grep -qxF "fn $name" "$fns"; then
            echo "STALE $id: the test of the plant is gone: no fn $name"
            stale=$((stale + 1))
        fi
    done
    echo "plant-each: $stale stale"
    [ "$stale" -eq 0 ] || exit 1
    exit 0
fi

failed=0
caught=0
mkdir -p target/plants
for id in $ids; do
    [ -f "$dir/$id.plant" ] || { echo "MISSED $id: no $dir/$id.plant"; failed=$((failed + 1)); continue; }
    read_plant "$id"
    wt=$root/target/plants/$id
    git worktree remove --force "$wt" > /dev/null 2>&1
    rm -rf "$wt"
    if ! git worktree add --quiet --detach "$wt" HEAD > /dev/null 2>&1; then
        echo "STALE $id: no worktree of HEAD"
        failed=$((failed + 1))
        continue
    fi
    if [ -z "$SWITCH" ] && ! git -C "$wt" apply "$root/$dir/$id.patch" 2> "$wt.apply.log"; then
        echo "STALE $id: the patch does not apply: $(head -1 "$wt.apply.log")"
        failed=$((failed + 1))
        git worktree remove --force "$wt" > /dev/null 2>&1
        continue
    fi
    log=$root/target/plants/$id.log
    (cd "$wt" && timeout "$LIMIT" sh -c "$RUN") > "$log" 2>&1
    rc=$?
    if [ "$rc" -ne 0 ] && shows_expect "$log"; then
        echo "caught $id ($ENTRY): exit $rc"
        caught=$((caught + 1))
    elif grep -q '^running 0 tests$' "$log" && ! grep -Eq '^running [1-9][0-9]* tests?$' "$log"; then
        echo "STALE $id ($ENTRY): RUN ran 0 tests: the test of the plant is gone"
        failed=$((failed + 1))
    else
        echo "MISSED $id ($ENTRY): exit $rc, and the output has no match of: $EXPECT"
        # The cause of a failed run is often far from its end: each panic,
        # failed test and error first, then the end of the output.
        grep -E -A3 'panicked at|^test .* FAILED$|^error|^FAIL|SKIP' "$log" | head -40 | sed 's/^/    /'
        echo "    ..."
        tail -15 "$log" | sed 's/^/    /'
        failed=$((failed + 1))
    fi
    git worktree remove --force "$wt" > /dev/null 2>&1
done
git worktree prune
echo "plant-each: $caught caught, $failed missed or stale"
[ "$failed" -eq 0 ]
