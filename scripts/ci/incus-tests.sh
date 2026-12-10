#!/bin/sh
# The tests of scripts/ci/range-root-tests.sh as root of an Incus system
# container on a runner of Ubuntu 24.04 (T-3352): the class of the host of
# podvm's users. The container maps a range of 65536 ids, has each
# capability in its user namespace, nesting on, and the seccomp filter of
# Incus with a listener that answers mknod(2) and setxattr(2) (C1759), as
# the test machines of the fleet (T-2997, T-2998, T-3350).
#
#   sh scripts/ci/range-root-tests.sh build LIST
#   sh scripts/ci/incus-tests.sh DEBS LIST
#
# DEBS keeps the packages of Incus (the cache of the job). Each package is
# pinned by its version and its SHA-256, from the index of
# pkgs.zabbly.com/incus/stable for noble, which the key of Zabbly signs
# (fingerprint 4EFC590696CB15B87C73A3AD82CC8797C838DCFD). Zabbly keeps the
# last builds only: when a pinned build leaves the pool, the cache of the
# job still holds it; else take the newest build of the index.
#
# The root file system of the container is ubuntu:24.04 (the C library of
# the runner, for the test binaries), pinned to a digest, with gcc,
# libc6-dev and busybox-static, which the tests run. Its /sbin/init sleeps:
# `incus exec` runs each command. The checkout, the test binaries and the
# binaries of the profile (podlab) go into the container at the same paths:
# the tests read them by their absolute paths.
set -eu
cd "$(dirname "$0")/../.." || exit 71
root=$PWD
[ "$#" = 2 ] || { echo "usage: incus-tests.sh DEBS LIST" >&2; exit 2; }
debs=$1
list=$2
version=7.7-ubuntu24.04-202612061645
pool=https://pkgs.zabbly.com/incus/stable/pool/main/i/incus
base=7dd94a8e56871daed10daf61d08decb50390db48e00d75ad1ff12cfa220433d2
client=d0d976618002c3273c62a4bf2ec2d0c271026b62f9575334697f184a11a48e0a
image=docker.io/library/ubuntu:24.04@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391
name=pod-range
su=
[ "$(id -u)" = 0 ] || su="sudo -n"

sh scripts/ci/fetch-tool.sh "$pool/incus-base_${version}_amd64.deb" "$base" "incus-base_${version}_amd64.deb" "$debs"
sh scripts/ci/fetch-tool.sh "$pool/incus-client_${version}_amd64.deb" "$client" "incus-client_${version}_amd64.deb" "$debs"
sh scripts/retry.sh $su apt-get update
sh scripts/retry.sh $su env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    "$debs/incus-client_${version}_amd64.deb" "$debs/incus-base_${version}_amd64.deb"
# Ubuntu keeps a user namespace with no capabilities from a process that
# no profile of AppArmor allows (scripts/ci/userns-tests.sh): the tests in
# the container make nested user namespaces.
restrict=/proc/sys/kernel/apparmor_restrict_unprivileged_userns
if [ -f "$restrict" ] && [ "$(cat "$restrict")" != 0 ]; then
    $su sh -c "echo 0 > $restrict"
fi
$su incus admin init --minimal
$su incus version

work=$(mktemp -d)
trap 'rm -rf "$work"; $su incus delete --force "$name" > /dev/null 2>&1 || true' EXIT
ref=$(sh scripts/pull-image.sh "$image")
docker rm -f "$name" > /dev/null 2>&1 || true
docker run --name "$name" "$ref" sh -c 'set -e
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -q
    apt-get install -y -q --no-install-recommends gcc libc6-dev busybox-static
    rm -rf /var/lib/apt/lists/*
    printf "#!/bin/sh\nexec sleep infinity\n" > /sbin/init
    chmod 755 /sbin/init'
docker export "$name" | gzip -1 > "$work/rootfs.tar.gz"
docker rm "$name" > /dev/null
printf 'architecture: x86_64\ncreation_date: %s\nproperties:\n  description: ubuntu 24.04 for the tests of T-3352\n' \
    "$(date +%s)" > "$work/metadata.yaml"
tar -C "$work" -czf "$work/metadata.tar.gz" metadata.yaml
$su incus image import "$work/metadata.tar.gz" "$work/rootfs.tar.gz" --alias "$name"
$su incus launch "$name" "$name" -c security.nesting=true \
    -c security.syscalls.intercept.mknod=true -c security.syscalls.intercept.setxattr=true

# The checkout with no target, each test binary, and the binaries of the
# profile beside deps/.
files=$work/files
# The paths go to tar from /, with no leading slash.
git ls-files -z | sed -z "s|^|${root#/}/|" > "$files"
while read -r dir exe; do
    printf '%s\0' "${exe#/}"
    prof=$(dirname "$(dirname "$exe")")
    find "$prof" -maxdepth 1 -type f -perm -u+x -print0 | sed -z 's|^/||'
done < "$list" >> "$files"
printf '%s\0' "${list#/}" >> "$files"
tar -C / --null -T "$files" -cf - | $su incus exec "$name" -- tar -C / -xf -
$su incus exec "$name" -- sh -c 'cat /proc/self/uid_map; grep ^Seccomp /proc/self/status'
$su incus exec "$name" --env PODVM_T486_BUSYBOX=/bin/busybox -- \
    sh "$root/scripts/ci/range-root-tests.sh" run incus "$list"
