#!/bin/sh
# The stand-in tailnet of pod-testkit (feature headscale, T-502) against
# headscale and tailscaled: the release binary of headscale 0.29.7 for Linux
# x86_64, checked by its SHA-256 (scripts/ci/fetch-tool.sh), and tailscaled
# and tailscale of Tailscale's image 1.104.7, pinned to the digest of its
# index (scripts/pull-image.sh; static Go binaries). These are the versions
# of podssh's images of its harness ts-headscale. The tests start headscale
# with its DERP server on 127.0.0.1, a target node with Tailscale SSH and a
# peer node, each a child process of the test. It needs docker.
#
#   sh scripts/ci/headscale-tests.sh              the tests of pod-testkit
#   sh scripts/ci/headscale-tests.sh --fetch DIR  the three programs in DIR
#
# The contract for a consumer: --fetch DIR puts headscale, tailscaled and
# tailscale in DIR; the consumer's tests then run with
# POD_TESTKIT_HEADSCALE_BIN=DIR and POD_TESTKIT_HEADSCALE=required, and call
# pod_testkit::headscale::Tailnet::start. POD_TESTKIT_HEADSCALE=required
# makes a skip a failure, and this run must say that the peer reached the
# target, that the target runs Tailscale SSH and that an unknown key was
# refused, so the check cannot pass by a skip. The programs go to
# RUNNER_TEMP, else TMPDIR, else /tmp.
set -eu
cd "$(dirname "$0")/../.." || exit 71
hs_version=0.29.7
hs_sha256=e827fc9b12d958bc95b081c4401dd63f8e0471d025b45b508535a920532150a8
ts_version=1.104.7
ts_image=docker.io/tailscale/tailscale:v$ts_version@sha256:72c1e19e0aedca96b8533bbb0b4368564410ff20b17e53b804eb6c1f04a31be4
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) ;;
    *) echo "headscale-tests: the pinned programs are for Linux x86_64 alone" >&2; exit 1 ;;
esac
dir=${RUNNER_TEMP:-${TMPDIR:-/tmp}}/headscale-$hs_version-tailscale-$ts_version
fetch=0
if [ "${1:-}" = --fetch ]; then
    [ -n "${2:-}" ] || { echo "usage: headscale-tests.sh [--fetch DIR]" >&2; exit 64; }
    fetch=1
    dir=$2
elif [ $# -gt 0 ]; then
    echo "usage: headscale-tests.sh [--fetch DIR]" >&2
    exit 64
fi
hs_name=headscale_${hs_version}_linux_amd64
sh scripts/ci/fetch-tool.sh \
    "https://github.com/juanfont/headscale/releases/download/v$hs_version/$hs_name" \
    "$hs_sha256" "$hs_name" "$dir"
cp "$dir/$hs_name" "$dir/headscale"
image=$(sh scripts/pull-image.sh "$ts_image")
box=$(docker create "$image")
for tool in tailscaled tailscale; do
    docker cp -L "$box:/usr/local/bin/$tool" "$dir/$tool" || { docker rm "$box" > /dev/null; exit 1; }
done
docker rm "$box" > /dev/null
"$dir/headscale" version
"$dir/tailscale" version
if [ "$fetch" = 1 ]; then
    exit 0
fi
out=$(POD_TESTKIT_HEADSCALE=required POD_TESTKIT_HEADSCALE_BIN="$dir" \
    cargo test --locked -p pod-testkit --features headscale --test headscale -- --nocapture 2>&1) ||
    { printf '%s\n' "$out"; exit 1; }
printf '%s\n' "$out"
for line in 'headscale: the peer reached the target through the tailnet' \
    'headscale: the target runs Tailscale SSH' 'headscale: an unknown pre-auth key was refused'; do
    if ! printf '%s\n' "$out" | grep -qxF "$line"; then
        echo "headscale-tests: the run did not say: $line" >&2
        exit 1
    fi
done
