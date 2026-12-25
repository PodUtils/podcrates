#!/bin/sh
# The proof of pod-tpm against two TPMs in software that it did not write
# (T-1222, calls C151 and C927): swtpm with libtpms (the packages that
# scripts/ci/swtpm.sh pins), and the simulator of the reference
# implementation, microsoft/ms-tpm-20-ref at the commit of its tag
# v1.83r1, built here (it publishes no binary and no image). The build
# binds the simulator to 127.0.0.1, where its source binds each address.
# Each test starts its own TPM: swtpm on a Unix socket, the simulator on a
# free port of 127.0.0.1. POD_TPM_TEST_SWTPM=required and
# POD_TPM_TEST_MSSIM=required make a skip a failure, and the run must say
# each line of the proof, so the check cannot pass by a skip. The run
# prints the time of TPM2_CreatePrimary on each. A key file of the crate
# goes to two tools of other parties against swtpm (T-1340,
# tests/keyfile_tools.rs): the OpenSSL provider tpm2-openssl with the swtpm
# TCTI of tpm2-tss (the packages of Ubuntu 24.04, pinned by version and
# SHA-256), and a Go program of go-tpm-keyfiles (tests/gokeyfile, its
# modules pinned by go.sum, built with Go 1.25.0).
# POD_TPM_TEST_OPENSSL=required and POD_TPM_TEST_KEYFILES=required make a
# skip a failure. It needs Ubuntu 24.04 on x86_64, git, go, a C compiler,
# autoconf, automake, autoconf-archive, pkg-config and the headers of
# OpenSSL. The builds go to RUNNER_TEMP, else TMPDIR, else /tmp.
set -eu
cd "$(dirname "$0")/../.." || exit 71
commit=ee21db0a941decd3cac67925ea3310873af60ab3
openssl_version=1.2.0-1build2
openssl_sha256=df95517bed80da15c76e1b3bdf8b6248b2ccdbee7a04d7561e26dfb9be4a6166
tcti_version=4.0.1-7.1ubuntu5
tcti_sha256=81c02096573098947ef5974767fecf2d7dfb682532f848351f871967dcba2785
sh scripts/ci/swtpm.sh
root() {
    if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi
}
installed() {
    dpkg-query -W -f '${Version}' "$1" 2>/dev/null || true
}
here=$(pwd)
if [ "$(installed tpm2-openssl)" != "$openssl_version" ] || [ "$(installed libtss2-tcti-swtpm0t64)" != "$tcti_version" ]; then
    debs=$(mktemp -d)
    # apt-get download writes as the user _apt when it can.
    chmod 0777 "$debs"
    (cd "$debs" && sh "$here/scripts/retry.sh" apt-get download -q \
        "tpm2-openssl=$openssl_version" "libtss2-tcti-swtpm0t64=$tcti_version")
    printf '%s  %s\n%s  %s\n' \
        "$openssl_sha256" "$debs/tpm2-openssl_${openssl_version}_amd64.deb" \
        "$tcti_sha256" "$debs/libtss2-tcti-swtpm0t64_${tcti_version}_amd64.deb" | sha256sum -c -
    root apt-get install -y -q --no-install-recommends --allow-downgrades \
        "$debs/tpm2-openssl_${openssl_version}_amd64.deb" "$debs/libtss2-tcti-swtpm0t64_${tcti_version}_amd64.deb"
    rm -rf "$debs"
fi
# A runner of GitHub keeps its Go releases in GOROOT_1_NN_X64; Go 1.21 or
# later gets the pinned Go of GOTOOLCHAIN itself.
if ! command -v go > /dev/null; then
    goroot=$(env | sed -n 's/^GOROOT_1_[0-9]*_X64=//p' | sort -V | tail -n 1)
    [ -n "$goroot" ] && PATH=$goroot/bin:$PATH
fi
command -v go > /dev/null || { echo "tpm-tests: go is not on the path" >&2; exit 1; }
build=${RUNNER_TEMP:-${TMPDIR:-/tmp}}
gokeyfile=$build/gokeyfile
(cd crates/pod-tpm/tests/gokeyfile && export GOTOOLCHAIN=go1.25.0 GOFLAGS=-mod=readonly CGO_ENABLED=0 &&
    sh "$here/scripts/retry.sh" go mod download && go build -trimpath -o "$gokeyfile" .)
dir=$build/ms-tpm-20-ref-$commit
simulator=$dir/TPMCmd/Simulator/src/tpm2-simulator
if [ ! -x "$simulator" ]; then
    rm -rf "$dir"
    git init -q "$dir"
    sh scripts/retry.sh git -C "$dir" fetch -q --depth 1 https://github.com/microsoft/ms-tpm-20-ref.git "$commit"
    git -C "$dir" checkout -q FETCH_HEAD
    if [ "$(git -C "$dir" rev-parse HEAD)" != "$commit" ]; then
        echo "tpm-tests: the source of the simulator is not the commit $commit" >&2
        exit 1
    fi
    server=$dir/TPMCmd/Simulator/src/TcpServer.c
    sed -i 's/^\(    MyAddress.sin_family = AF_INET;\)$/\1\n    MyAddress.sin_addr.s_addr = htonl(INADDR_LOOPBACK);/' "$server"
    if [ "$(grep -c 'htonl(INADDR_LOOPBACK)' "$server")" != 1 ]; then
        echo "tpm-tests: the bind of the simulator to 127.0.0.1 did not apply to $server" >&2
        exit 1
    fi
    start=$(date +%s)
    (cd "$dir/TPMCmd" && ./bootstrap > /dev/null && ./configure -q > /dev/null && make -s -j4 > /dev/null)
    echo "tpm-tests: ms-tpm-20-ref $commit built in $(($(date +%s) - start)) s"
fi
out=$(POD_TPM_TEST_SWTPM=required POD_TPM_TEST_MSSIM=required POD_TPM_TEST_MSSIM_BIN="$simulator" \
    POD_TPM_TEST_OPENSSL=required POD_TPM_TEST_KEYFILES=required POD_TPM_TEST_KEYFILES_BIN="$gokeyfile" \
    cargo test --locked -p pod-tpm --features device,soft --test swtpm --test mssim --test soft \
    --test keyfile_tools -- --nocapture 2>&1) || { printf '%s\n' "$out"; exit 1; }
printf '%s\n' "$out"
for tpm in swtpm ms-tpm-20-ref; do
    for line in 'the policy digest of PolicyPCR is the crate'"'"'s' \
        'a key sealed to PCR 7 signed, and p256 verified the signature' \
        'after PCR_Extend of PCR 7 the key was refused' \
        'the policy digest of PolicyAuthorize is the crate'"'"'s' \
        'a signed policy of the new state let the key sign again' \
        'a copy of the key file did not load in a second TPM' \
        'a signature by the password of a key under a policy was refused' \
        'a ticket of nothing was refused outside a trial' \
        'with an owner'"'"'s password and no kept storage key, one line said both reasons' \
        'with an owner'"'"'s password, the key was made under the kept storage key and signed'; do
        # Two tests write at once, so a line can begin behind the words of another.
        if ! printf '%s\n' "$out" | grep -qF "$tpm: $line"; then
            echo "tpm-tests: the run did not say: $tpm: $line" >&2
            exit 1
        fi
    done
    if ! printf '%s\n' "$out" | grep -qF "$tpm: TPM2_CreatePrimary of the storage primary took "; then
        echo "tpm-tests: the run did not time TPM2_CreatePrimary on $tpm" >&2
        exit 1
    fi
done
for line in 'go-tpm-keyfiles loaded a key file of the crate, ran its PolicyPCR and signed; p256 verified it' \
    'after PCR_Extend of PCR 7 go-tpm-keyfiles was refused' \
    'go-tpm-keyfiles read a key under signed policies; it runs no TPM2_PolicyAuthorize, so no signature' \
    'tpm2-openssl did not read a key file of the crate with a policy' \
    'tpm2-openssl loaded a key of the crate with no policy in its file; the TPM refused its password' \
    'the crate read and loaded a key file of tpm2-openssl, and p256 verified its signature'; do
    if ! printf '%s\n' "$out" | grep -qF "swtpm: $line"; then
        echo "tpm-tests: the run did not say: swtpm: $line" >&2
        exit 1
    fi
done
