#!/bin/sh
# zig and cargo-zigbuild for a job of Linux x86_64 or aarch64 (T-355, call C152).
# DIR holds the archives: a cache step of the workflow keeps it, keyed by
# ZIG_SHA256 and ZIGBUILD_SHA256. Both come from the releases of
# static-pkgs (linux-amd64 and linux-arm64 archives), and
# scripts/ci/fetch-tool.sh checks
# each archive by its SHA-256 on each run, also from the cache.
#
#   sh scripts/ci/zig-tools.sh DIR
#
# The environment gives ZIG_VERSION, ZIG_SHA256, ZIGBUILD_VERSION and
# ZIGBUILD_SHA256. The directories of zig and cargo-zigbuild go to
# GITHUB_PATH when it is set, else to the output. On aarch64 the pins of the
# archives are ZIG_SHA256_ARM64 and ZIGBUILD_SHA256_ARM64.
set -eu
dir=${1:-}
[ -n "$dir" ] || { echo "usage: zig-tools.sh DIR" >&2; exit 64; }
: "${ZIG_VERSION:?}" "${ZIG_SHA256:?}" "${ZIGBUILD_VERSION:?}" "${ZIGBUILD_SHA256:?}"
case $(uname -m) in
    aarch64)
        arch=arm64
        ZIG_SHA256=${ZIG_SHA256_ARM64:?}
        ZIGBUILD_SHA256=${ZIGBUILD_SHA256_ARM64:?}
        ;;
    *) arch=amd64 ;;
esac
here=$(dirname "$0")
base=https://github.com/PodUtils/static-pkgs/releases/download
mkdir -p "$dir"
sh "$here/fetch-tool.sh" "$base/zig-$ZIG_VERSION/zig-$ZIG_VERSION-linux-$arch.tar.gz" \
    "$ZIG_SHA256" . "$dir/zig"
sh "$here/fetch-tool.sh" \
    "$base/cargo-zigbuild-$ZIGBUILD_VERSION/cargo-zigbuild-$ZIGBUILD_VERSION-linux-$arch.tar.gz" \
    "$ZIGBUILD_SHA256" ./bin/cargo-zigbuild "$dir/bin"
out=${GITHUB_PATH:-/dev/stdout}
echo "$dir/zig/bin" >> "$out"
echo "$dir/bin" >> "$out"
