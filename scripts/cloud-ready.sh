#!/bin/sh
# Report hosted build tools without installing tools or changing the checkout.
set -u
cd "$(dirname "$0")/.." || exit 1
# shellcheck source=scripts/cloud-env.sh
. ./scripts/cloud-env.sh
export RUSTUP_AUTO_INSTALL=0

missing=0
have_version() {
    tool=$1
    shift
    if version=$("$@" 2>/dev/null); then
        printf '%s: %s\n' "$tool" "$(printf '%s\n' "$version" | sed -n '1p')"
    else
        printf '%s: missing or not usable\n' "$tool"
        return 1
    fi
}

printf 'CARGO_BUILD_JOBS=%s\n' "$CARGO_BUILD_JOBS"
have_version git git --version || missing=1
have_version rustup rustup --version || missing=1
have_version cargo cargo --version || missing=1
have_version rustc rustc --version || missing=1
if ! have_version python3 python3 --version ||
    ! python3 -IB -c 'import tomllib' >/dev/null 2>&1; then
    echo "Repository checks need Python 3.11 or newer with tomllib first on PATH."
    echo "On Linux x86_64: sh scripts/cloud-setup.sh --pinned-tools"
    missing=1
fi
if ! python3 -IB -c 'import yaml' >/dev/null 2>&1 &&
    ! /usr/bin/python3 -IB -c 'import yaml' >/dev/null 2>&1; then
    echo "Workflow checks need PyYAML in python3 or /usr/bin/python3."
    echo "On Ubuntu: sudo apt-get install -y python3-yaml"
    missing=1
fi
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck --version | sed -n 's/^version: /shellcheck: /p'
else
    echo "shellcheck: missing"
    echo "ShellCheck coverage is skipped."
    echo "Run sh scripts/cloud-setup.sh --dev-tools (or --pinned-tools on Linux x86_64)."
fi
have_version groff groff --version || echo "Manual rendering with groff is unavailable."
if have_version systemd-analyze systemd-analyze --version; then
    systemd_major=$(printf '%s\n' "$version" |
        awk 'NR == 1 && $1 == "systemd" && $2 ~ /^[0-9]+/ { sub(/[^0-9].*/, "", $2); print $2 }')
    if [ -n "$systemd_major" ] && [ "$systemd_major" -lt 255 ]; then
        echo "pod-unit systemd verify test fails here (systemd-analyze <255)."
        echo "Use the Ubuntu 24.04 verifier procedure in docs/hosted-sessions.md."
    fi
else
    echo "Tests that require systemd-analyze are skipped."
fi
if ! have_version qemu-system-x86_64 qemu-system-x86_64 --version ||
    [ "$version" != "${version#QEMU emulator version 6.2}" ]; then
    echo "On Linux x86_64: sh scripts/cloud-setup.sh --pinned-tools"
fi
if command -v mandoc >/dev/null 2>&1; then
    echo "mandoc: available ($(command -v mandoc))"
else
    echo "Manual lint with mandoc is unavailable."
fi
static=0
have_version zig zig version || static=1
have_version cargo-zigbuild cargo-zigbuild --version || static=1
target=x86_64-unknown-linux-musl
if rustup target list --installed 2>/dev/null | grep -qx "$target"; then
    echo "$target: installed"
else
    echo "$target: missing"
    static=1
fi
if [ "$static" = 1 ]; then
    echo "Static coverage is unavailable; check.sh skips it without Zig."
    echo "Run sh scripts/cloud-setup.sh to prepare the static builds."
fi
# The Worker class of scripts/check-wasm.sh needs both wasm32 targets.
for target in wasm32-unknown-unknown wasm32-wasip1; do
    if rustup target list --installed 2>/dev/null | grep -qx "$target"; then
        echo "$target: installed"
    else
        echo "$target: missing; check.sh skips the Worker class. Run sh scripts/cloud-setup.sh."
    fi
done
exit "$missing"
