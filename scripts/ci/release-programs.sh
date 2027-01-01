#!/bin/sh
# The programs that a release publishes, each built and checked one way:
# ci.yml and release.yml call this script, so that a release meets no check
# that no run of ci passed.
#
#   sh scripts/ci/release-programs.sh TARGET
#
# TARGET is a Linux musl target, with zig and cargo-zigbuild on PATH. Each
# program is then in target/TARGET/release. Exit 1 at the first program that
# does not build or does not pass a check.
set -eu
target=${1:-}
[ -n "$target" ] || { echo "usage: release-programs.sh TARGET" >&2; exit 64; }
# The date of a man page is the time of the commit.
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
export SOURCE_DATE_EPOCH
# One row for each program: package, feature, binary.
while IFS=: read -r package feature bin; do
    cargo zigbuild --locked --release --target "$target" -p "$package" --features "$feature" --bin "$bin"
    exe=target/$target/release/$bin
    sh scripts/check-static.sh "$exe"
    python3 -I scripts/check-strings.py "$exe"
    # The programs with the allocator of pod-alloc.
    case $bin in
        podlab | podrelay | podportal) sh scripts/check-alloc.sh "$exe" ;;
    esac
    echo "release-programs: $target $bin: $(wc -c < "$exe") bytes"
done <<'EOF'
pod-lab:cli:podlab
pod-testkit:github:pod-fake-github
pod-testkit:githome:pod-fake-githome
pod-release:cli:pod-release
pod-relay-serve:cli:podrelay
pod-portal:cli:podportal
EOF
