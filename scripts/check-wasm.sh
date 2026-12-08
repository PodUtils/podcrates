#!/bin/sh
# The check of the Worker class (call C1684; docs/design.md, section 7).
# For each crate of scripts/wasm-class.txt:
#
# 1. Build its module: examples/wasm-probe with the feature of the crate
#    alone, in release, for wasm32-unknown-unknown.
# 2. scripts/check-wasm.py: no import, the function probe_NAME is
#    exported, and the module is under its budget.
# 3. Run probe_NAME under wasmtime: it must return 1. A read of the clock
#    or of random bytes with no source traps here.
# 4. Run the tests of the crate on wasm32-wasip1 under wasmtime.
#
#   sh scripts/check-wasm.sh [--plant-import | --plant-clock]
#
# A plant builds each module with a planted defect and stops after step 3:
# --plant-import adds an import of the host (step 2 must fail),
# --plant-clock reads the system clock (step 3 must fail).
#
# It needs the targets wasm32-unknown-unknown and wasm32-wasip1. wasmtime is
# $WASMTIME, else the release of upstream in $WASMTIME_DIR (default
# $PODCRATES_TOOLS/wasmtime), checked by its SHA-256.
set -eu
cd "$(dirname "$0")/.."
WASMTIME_VERSION=51.0.1
plant=
case "${1:-}" in
    "") ;;
    --plant-import) plant="plant-import" ;;
    --plant-clock) plant="plant-clock" ;;
    *) echo "usage: sh scripts/check-wasm.sh [--plant-import | --plant-clock]" >&2; exit 64 ;;
esac
if [ -z "${WASMTIME:-}" ]; then
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64)
            arch=x86_64
            sum=8c811009ab8a6eb455848db88de26b4f907fda6369327eb8f836e2c1c05f48f8
            ;;
        Linux-aarch64 | Linux-arm64)
            arch=aarch64
            sum=84646ecd42823fb3cbec4479d0c0c629f0e99bf441a73e3bbee0366658ca729a
            ;;
        *) echo "check-wasm: no pinned wasmtime for $(uname -s) $(uname -m): set WASMTIME" >&2; exit 1 ;;
    esac
    dir=${WASMTIME_DIR:-${PODCRATES_TOOLS:-$HOME/.local/podcrates}/wasmtime}
    name=wasmtime-v$WASMTIME_VERSION-$arch-linux
    sh scripts/ci/fetch-tool.sh \
        "https://github.com/bytecodealliance/wasmtime/releases/download/v$WASMTIME_VERSION/$name.tar.xz" \
        "$sum" "$name/wasmtime" "$dir" >&2
    WASMTIME=$dir/wasmtime
fi
target=${CARGO_TARGET_DIR:-target}
out=$target/wasm-class
mkdir -p "$out"
# The time of the first vector of the token: a Worker gives its own clock.
now_ms=1767225600000
n=0
# Each command reads /dev/null: the list is the input of the loop.
while read -r crate budget allow; do
    case "$crate" in "" | "#"*) continue ;; esac
    n=$((n + 1))
    features=$crate
    [ -z "$plant" ] || features="$crate $plant"
    cargo build --locked -q --release --target wasm32-unknown-unknown -p wasm-probe \
        --no-default-features --features "$features" < /dev/null
    wasm=$out/$crate.wasm
    cp "$target/wasm32-unknown-unknown/release/wasm_probe.wasm" "$wasm"
    probe=probe_$(echo "$crate" | tr - _)
    set -- --budget "$budget" --export "$probe"
    for module in $allow; do set -- "$@" --allow "$module"; done
    python3 -I scripts/check-wasm.py "$wasm" "$@"
    if ! got=$(RUST_BACKTRACE=0 "$WASMTIME" run --invoke "$probe" "$wasm" "$now_ms" < /dev/null 2> "$out/$crate.err"); then
        grep -v "^warning: using .--invoke" "$out/$crate.err" | head -8 >&2
        echo "check-wasm: $crate: $probe trapped under wasmtime" >&2
        exit 1
    fi
    if [ "$got" != 1 ]; then
        echo "check-wasm: $crate: $probe returned '$got', not 1" >&2
        exit 1
    fi
    echo "check-wasm: $crate: $probe returned 1 under wasmtime $WASMTIME_VERSION"
    [ -z "$plant" ] || continue
    # The tests read their vectors by an absolute path: the runner opens the
    # checkout to the module.
    CARGO_TARGET_WASM32_WASIP1_RUNNER="$WASMTIME run --dir=$(pwd)" \
        cargo test --locked -q -p "$crate" --target wasm32-wasip1 < /dev/null
done < scripts/wasm-class.txt
[ "$n" -gt 0 ] || { echo "check-wasm: no crate in scripts/wasm-class.txt" >&2; exit 1; }
echo "check-wasm: $n crates of the Worker class: ok"
