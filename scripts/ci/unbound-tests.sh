#!/bin/sh
# The DNS carrier of pod-link through unbound with its default settings
# (T-1169, PodUtils/podssh#349): the package unbound 1.19.2-1ubuntu3 of
# Ubuntu 24.04 (noble), checked by its SHA-256. The versions of the noble
# release stay in the archive, where a version of noble-updates can go.
# The script installs the libraries of the package and unpacks its
# program, and it does not install the package: the package starts a
# service of the system on port 53. The test target dns_unbound starts
# unbound on 127.0.0.1 alone.
# POD_LINK_TEST_UNBOUND=required makes a skip a failure, and the run must
# say each line below, so the check cannot pass by a skip. It needs
# apt-get, sha256sum and root or sudo. The package goes to RUNNER_TEMP,
# else TMPDIR, else /tmp.
set -eu
cd "$(dirname "$0")/../.." || exit 71
here=$(pwd)
version=1.19.2-1ubuntu3
sha256=8ee98c9dfd1ffd7ed78a0b32a35383a5d8e63b46610b8b0e3701bebbdf334cd7
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) ;;
    *) echo "unbound-tests: the pinned package is for Linux x86_64 alone" >&2; exit 1 ;;
esac
case "$(. /etc/os-release && echo "$ID-$VERSION_ID")" in
    ubuntu-24.04) ;;
    *) echo "unbound-tests: the pinned package is of Ubuntu 24.04" >&2; exit 1 ;;
esac
root() {
    if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi
}
dir=${RUNNER_TEMP:-${TMPDIR:-/tmp}}/unbound-$version
deb=$dir/unbound_${version}_amd64.deb
mkdir -p "$dir"
if [ ! -f "$deb" ]; then
    root sh scripts/retry.sh apt-get update -q
    # apt-get download writes as the user _apt when it can: a directory of
    # mode 0755 that root owns takes no file of it.
    chmod 0777 "$dir"
    (cd "$dir" && sh "$here/scripts/retry.sh" apt-get download -q "unbound=$version")
fi
echo "$sha256  $deb" | sha256sum -c -
# The libraries of the package's Depends, less adduser and libc6; a
# library that the runner has stays at its version.
root sh scripts/retry.sh apt-get install -y -q --no-install-recommends --no-upgrade libevent-2.1-7t64 libhiredis1.1.0 \
    libnghttp2-14 libprotobuf-c1 libpython3.12t64 libssl3t64 libsystemd0
rm -rf "$dir/root"
dpkg-deb -x "$deb" "$dir/root"
program=$dir/root/usr/sbin/unbound
"$program" -V | head -n 1
out=$(POD_LINK_TEST_UNBOUND=required POD_LINK_TEST_UNBOUND_BIN="$program" \
    cargo test --locked -p pod-link --all-features --test dns_unbound -- --nocapture 2>&1) ||
    { printf '%s\n' "$out"; exit 1; }
printf '%s\n' "$out"
for line in 'unbound: a link carried 32 KiB each way' \
    'unbound: a second link through the same resolver carried 8 KiB each way' \
    'unbound: the listener answered the queries of the minimised names'; do
    if ! printf '%s\n' "$out" | grep -qxF "$line"; then
        echo "unbound-tests: the run did not say: $line" >&2
        exit 1
    fi
done
