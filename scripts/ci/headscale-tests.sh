#!/bin/sh
# The stand-in tailnet of pod-testkit (feature headscale, T-502) against
# headscale and tailscaled: the release binary of headscale 0.29.7 for Linux
# x86_64, and the static tailscaled and tailscale 1.106.3 of
# PodUtils/static-pkgs (release tailscale-1.106.3.1), each checked by its
# SHA-256 (scripts/ci/fetch-tool.sh). The tests start headscale with its DERP
# server on 127.0.0.1, a target node with Tailscale SSH and a peer node, each
# a child process of the test.
#
#   sh scripts/ci/headscale-tests.sh              the tests of pod-testkit
#   sh scripts/ci/headscale-tests.sh --bed        the test bed of the relays
#   sh scripts/ci/headscale-tests.sh --fetch DIR  the three programs in DIR
#
# --bed runs the test bed of the three relays of pod-relay-serve on the
# loopback (T-3111): a tailscaled pair through DERP region 900 of the daemon
# alone, an iroh pair through its iroh relay alone, and a session of its ssh
# relay, each to one TCP target.
#
# The contract for a consumer: --fetch DIR puts headscale, tailscaled and
# tailscale in DIR; the consumer's tests then run with
# POD_TESTKIT_HEADSCALE_BIN=DIR and POD_TESTKIT_HEADSCALE=required, and call
# pod_testkit::headscale::Tailnet::start. POD_TESTKIT_HEADSCALE=required
# makes a skip a failure, and each run must say the lines of its tests, so
# the check cannot pass by a skip. The programs go to RUNNER_TEMP, else
# TMPDIR, else /tmp.
set -eu
cd "$(dirname "$0")/../.." || exit 71
hs_version=0.29.7
hs_sha256=e827fc9b12d958bc95b081c4401dd63f8e0471d025b45b508535a920532150a8
ts_version=1.106.3
ts_release=https://github.com/PodUtils/static-pkgs/releases/download/tailscale-$ts_version.1
ts_sha256=5ee70c8eb66d7f054051ce87fca173d09199407a513ccd43f68630be4611bfb3
tsd_sha256=17d299d0d7a9e188516729bc56fb1d95378b90bb0c8798e77fce41685864ab37
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) ;;
    *) echo "headscale-tests: the pinned programs are for Linux x86_64 alone" >&2; exit 1 ;;
esac
dir=${RUNNER_TEMP:-${TMPDIR:-/tmp}}/headscale-$hs_version-tailscale-$ts_version
fetch=0
bed=0
usage="usage: headscale-tests.sh [--bed | --fetch DIR]"
if [ "${1:-}" = --fetch ]; then
    [ -n "${2:-}" ] || { echo "$usage" >&2; exit 64; }
    fetch=1
    dir=$2
elif [ "${1:-}" = --bed ] && [ $# = 1 ]; then
    bed=1
elif [ $# -gt 0 ]; then
    echo "$usage" >&2
    exit 64
fi
hs_name=headscale_${hs_version}_linux_amd64
sh scripts/ci/fetch-tool.sh \
    "https://github.com/juanfont/headscale/releases/download/v$hs_version/$hs_name" \
    "$hs_sha256" "$hs_name" "$dir"
cp "$dir/$hs_name" "$dir/headscale"
sh scripts/ci/fetch-tool.sh "$ts_release/tailscale-x86_64-Linux-full" "$ts_sha256" tailscale-x86_64-Linux-full "$dir"
sh scripts/ci/fetch-tool.sh "$ts_release/tailscaled-x86_64-Linux-full" "$tsd_sha256" tailscaled-x86_64-Linux-full "$dir"
cp "$dir/tailscale-x86_64-Linux-full" "$dir/tailscale"
cp "$dir/tailscaled-x86_64-Linux-full" "$dir/tailscaled"
"$dir/headscale" version
"$dir/tailscale" version
if [ "$fetch" = 1 ]; then
    exit 0
fi
if [ "$bed" = 1 ]; then
    out=$(POD_TESTKIT_HEADSCALE=required POD_TESTKIT_HEADSCALE_BIN="$dir" \
        cargo test --locked -p pod-relay-serve --all-features --test bed -- --nocapture 2>&1) ||
        { printf '%s\n' "$out"; exit 1; }
    lines='bed: tailscaled pair through region 900: pass
bed: iroh pair through the relay alone: pass
bed: ssh session to the target: pass'
else
    out=$(POD_TESTKIT_HEADSCALE=required POD_TESTKIT_HEADSCALE_BIN="$dir" \
        cargo test --locked -p pod-testkit --features headscale --test headscale -- --nocapture 2>&1) ||
        { printf '%s\n' "$out"; exit 1; }
    lines='headscale: the peer reached the target through the tailnet
headscale: the target runs Tailscale SSH
headscale: an unknown pre-auth key was refused'
fi
printf '%s\n' "$out"
printf '%s\n' "$lines" | while IFS= read -r line; do
    if ! printf '%s\n' "$out" | grep -qF "$line"; then
        echo "headscale-tests: the run did not say: $line" >&2
        exit 1
    fi
done
