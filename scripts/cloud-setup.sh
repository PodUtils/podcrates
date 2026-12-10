#!/bin/sh
# Make a Linux host or a cloud session ready for the static builds: rustup
# and the toolchain of rust-toolchain.toml, the musl targets, zig and
# cargo-zigbuild. Each step is skipped when its tool is there. The versions
# of zig and cargo-zigbuild are the ones of the CI workflows.
#
#   sh scripts/cloud-setup.sh [--pinned-tools] [--dev-tools] [--test-machine] [TARGET...]
#
# With no TARGET, it adds x86_64-unknown-linux-musl, and wasm32-unknown-unknown
# and wasm32-wasip1 for the Worker class (scripts/check-wasm.sh). A new shell finds
# cargo, rustup, zig and cargo-zigbuild with `. ./scripts/cloud-env.sh`.
# --pinned-tools adds podvm, QEMU, Python, ShellCheck and cargo-deny
# from pinned PodUtils releases on Linux x86_64.
# --dev-tools also installs the tools of the optional checks that the host
# does not have (shellcheck for check.sh, groff and mandoc for
# check-man.sh) with apt-get, as root or with sudo that asks for no
# password (also a sudo for apt-get alone); else it names them.
# --test-machine also makes the host ready to reach a test machine of the
# operator's fleet: `sh scripts/test-machine.sh setup` (podssh, OpenSSH,
# a key and the block of ~/.ssh/config; docs/session-protocol.md).
set -eu
dev_tools=0
pinned_tools=0
test_machine=0
targets=
for arg in "$@"; do
    case "$arg" in
        --dev-tools) dev_tools=1 ;;
        --pinned-tools) pinned_tools=1 ;;
        --test-machine) test_machine=1 ;;
        -h | --help) awk 'NR > 1 && !/^#/ { exit } NR > 1' "$0" | sed 's/^# \{0,1\}//' && exit 0 ;;
        -*) echo "usage: sh scripts/cloud-setup.sh [--pinned-tools] [--dev-tools] [--test-machine] [TARGET...]" >&2 && exit 64 ;;
        *) targets="$targets $arg" ;;
    esac
done
# A target name has no space: the split is safe.
# shellcheck disable=SC2086
set -- $targets
here=$(cd "$(dirname "$0")" && pwd)
# rustup reads rust-toolchain.toml in the directory of the command.
cd "$here/.."
ZIG_VERSION=${ZIG_VERSION:-0.17.1}
ZIGBUILD_VERSION=${ZIGBUILD_VERSION:-0.24.1}
# zig and cargo-zigbuild: the archives of static-pkgs for the machine of the
# host, with the SHA-256 sums of their SHA256SUMS.
case "$(uname -m)" in
    aarch64 | arm64)
        pkg_arch=arm64
        zig_sum=b54572516ca1cfb12c0ed937aa6b9e3db4084fd1bffffb2a0cd8036c66636ef3
        zigbuild_sum=863d94ba0177228abd49e165401383fe7beaeba9b1c270d591ba87faf662f41d
        ;;
    *)
        pkg_arch=amd64
        zig_sum=d4c9a0128044a12e7c56b8da0a81bd307c7f8cc4e0be38fc734b7af4ed9d8682
        zigbuild_sum=3998775f170be8a24708d75f08f6778593f5cf334a1e697dac7e82dee4e76b79
        ;;
esac
ZIG_SHA256=${ZIG_SHA256:-$zig_sum}
ZIGBUILD_SHA256=${ZIGBUILD_SHA256:-$zigbuild_sum}
static_pkgs=https://github.com/PodUtils/static-pkgs/releases/download
RUSTUP_VERSION=${RUSTUP_VERSION:-1.29.3}
tools=${PODCRATES_TOOLS:-$HOME/.local/podcrates}
cargo_bin=${CARGO_HOME:-$HOME/.cargo}/bin
mkdir -p "$HOME/.local/bin" "$tools"
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) PATH=$HOME/.local/bin:$PATH && export PATH ;; esac
# Two setups at the same time install each tool once.
if command -v flock > /dev/null 2>&1; then
    exec 9> "$tools/setup.lock"
    flock -w 900 9 || { echo "cloud-setup: $tools/setup.lock is held" >&2; exit 1; }
fi
# A limit of time for each long step; a host with no timeout(1) runs it
# with no limit.
bounded() {
    if command -v timeout > /dev/null 2>&1; then
        timeout "$@"
    else
        shift
        "$@"
    fi
}

# A fresh host or a local machine with no rustup: the installer of the Rust
# project, checked by the SHA-256 of its .sha256 file, with no toolchain
# and no change of the profile of the shell.
if ! command -v rustup > /dev/null 2>&1 && [ ! -x "$cargo_bin/rustup" ]; then
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64)
            arch=x86_64
            sum=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
            ;;
        Linux-aarch64 | Linux-arm64)
            arch=aarch64
            sum=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282
            ;;
        *)
            echo "cloud-setup: no pinned rustup-init for $(uname -s) $(uname -m): install rustup" >&2
            exit 1
            ;;
    esac
    sh "$here/ci/fetch-tool.sh" \
        "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/$arch-unknown-linux-gnu/rustup-init" \
        "$sum" rustup-init "$tools/rustup"
    bounded 300 "$tools/rustup/rustup-init" -y --no-modify-path --default-toolchain none < /dev/null
fi
if [ -x "$cargo_bin/rustup" ]; then
    case ":$PATH:" in *":$cargo_bin:"*) ;; *) PATH=$cargo_bin:$PATH && export PATH ;; esac
    for tool in cargo rustc rustup; do
        if [ ! -e "$HOME/.local/bin/$tool" ] && [ ! -L "$HOME/.local/bin/$tool" ]; then
            ln -s "$cargo_bin/$tool" "$HOME/.local/bin/$tool"
        fi
    done
fi
# The toolchain of rust-toolchain.toml, when rustup does not have it yet.
if ! RUSTUP_AUTO_INSTALL=0 rustup which cargo > /dev/null 2>&1; then
    bounded 900 rustup toolchain install --no-self-update < /dev/null
fi

[ "$#" -gt 0 ] || set -- x86_64-unknown-linux-musl wasm32-unknown-unknown wasm32-wasip1
bounded 600 rustup target add "$@" < /dev/null

if ! command -v zig > /dev/null 2>&1; then
    zig=$tools/zig-$ZIG_VERSION-$pkg_arch/bin/zig
    if [ ! -x "$zig" ]; then
        sh "$here/ci/fetch-tool.sh" \
            "$static_pkgs/zig-$ZIG_VERSION/zig-$ZIG_VERSION-linux-$pkg_arch.tar.gz" \
            "$ZIG_SHA256" . "$tools/zig-$ZIG_VERSION-$pkg_arch"
    fi
    ln -sf "$zig" "$HOME/.local/bin/zig"
fi
# `cargo zigbuild --version` is refused as an argument of the build; the
# binary itself prints its version.
if ! cargo-zigbuild --version > /dev/null 2>&1; then
    if [ "$(uname -s)" = Linux ]; then
        sh "$here/ci/fetch-tool.sh" \
            "$static_pkgs/cargo-zigbuild-$ZIGBUILD_VERSION/cargo-zigbuild-$ZIGBUILD_VERSION-linux-$pkg_arch.tar.gz" \
            "$ZIGBUILD_SHA256" ./bin/cargo-zigbuild "$tools/bin"
        ln -sf "$tools/bin/cargo-zigbuild" "$HOME/.local/bin/cargo-zigbuild"
    else
        cargo install --locked --quiet cargo-zigbuild --version "$ZIGBUILD_VERSION"
    fi
fi
if [ "$pinned_tools" = 1 ]; then
    if [ "$(uname -s)-$(uname -m)" != Linux-x86_64 ]; then
        echo "cloud-setup: --pinned-tools needs Linux x86_64" >&2
        exit 64
    fi
    while read -r tool url sum; do
        asset=${url##*/}
        sh "$here/ci/fetch-tool.sh" "$url" "$sum" "$asset" "$tools/pinned/bin"
        ln -sf "$tools/pinned/bin/$asset" "$HOME/.local/bin/$tool"
    done <<'PINS'
podvm https://github.com/PodUtils/podvm/releases/download/v0.2.0-beta.43/podvm-x86_64 0e639148ca80298af1a70c354c644bfd314d2bf36b33cf27cca3e0777bd50efe
shellcheck https://github.com/PodUtils/static-pkgs/releases/download/shellcheck-0.12.0/shellcheck-x86_64-Linux-full 2e1c33d3178d2638978618a20bdb9d0dc099899d2570d91a6f5cc37224aece46
cargo-deny https://github.com/PodUtils/static-pkgs/releases/download/cargo-deny-0.22.2/cargo-deny-x86_64-Linux-full da62dad53fba572b3757248afee158e1d9e235f87d4e4956bf6d197ee9d6abc2
PINS
    python_url=https://github.com/PodUtils/static-pkgs/releases/download/python3-3.15.2.1/python3-3.15.2.1-linux-amd64.tar.gz
    python_dir=$tools/pinned/python
    sh "$here/ci/fetch-tool.sh" "$python_url" \
        dc7b4050f758b577ce588918b6a3058f3b3c2524a0906e3f18a8cade4716aa43 \
        ./bin/python3.15 "$python_dir"
    tar -xzf "$python_dir/${python_url##*/}" -C "$python_dir" ./bin ./lib
    ln -sf "$python_dir/bin/python3" "$HOME/.local/bin/python3"
    PATH=$HOME/.local/bin:$PATH sh "$here/ci/static-qemu.sh" "$tools/pinned/qemu"
    for tool in qemu-system-x86_64 qemu-system-aarch64 qemu-img; do
        ln -sf "$tools/pinned/qemu/bin/$tool" "$HOME/.local/bin/$tool"
    done
fi
if [ "$dev_tools" = 1 ]; then
    missing=
    for tool in shellcheck groff mandoc; do
        command -v "$tool" > /dev/null 2>&1 || missing="$missing $tool"
    done
    # sudo -E keeps DEBIAN_FRONTEND and the proxy variables that apt-get
    # needs; a host that allows only "sudo apt-get" gets plain sudo -n.
    sudo=none
    if [ "$(id -u)" = 0 ]; then
        sudo=
    elif command -v sudo > /dev/null 2>&1 && sudo -n -E true 2> /dev/null; then
        sudo="sudo -n -E"
    elif command -v sudo > /dev/null 2>&1 && sudo -n apt-get --version > /dev/null 2>&1; then
        sudo="sudo -n"
    fi
    if [ -z "$missing" ]; then
        :
    elif command -v apt-get > /dev/null 2>&1 && [ "$sudo" != none ]; then
        DEBIAN_FRONTEND=noninteractive
        export DEBIAN_FRONTEND
        # A failed source fails the update: the install then uses the lists
        # that apt has.
        # $sudo and $missing are lists of words: not quoted on purpose.
        # shellcheck disable=SC2086
        bounded 300 $sudo apt-get update -qq < /dev/null ||
            echo "cloud-setup: apt-get update failed; the install uses the lists that apt has" >&2
        # shellcheck disable=SC2086
        bounded 300 $sudo apt-get install -y -qq --no-install-recommends $missing < /dev/null ||
            echo "cloud-setup: apt-get did not install$missing" >&2
    else
        echo "cloud-setup: install$missing by hand (no apt-get, or no root and no sudo with no password)" >&2
    fi
fi
if [ "$test_machine" = 1 ]; then
    sh "$here/test-machine.sh" setup
fi
echo "cloud-setup: ready ($(zig version 2> /dev/null || echo "zig not on PATH: add \$HOME/.local/bin"))"
