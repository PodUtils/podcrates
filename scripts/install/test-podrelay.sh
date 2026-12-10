#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The test of the installer of podrelay (scripts/install/podrelay.sh) as a
# release stamps it, against the mirror of scripts/install/mirror.py. The
# core has its own test (scripts/install/test.sh): this one tests what is
# of podrelay: the assets of Linux, the self-check by print-unit, a target
# that has no asset, the offline bundle and the labs of podlab. No network.
#
#   sh scripts/install/test-podrelay.sh [--strict]
#
# PODRELAY is the podrelay binary of the assets (default:
# target/release/podrelay; else a program of sh). PODLAB is the podlab
# binary of the labs (default: target/release/podlab). A lab that this host
# cannot hold is a skip; with --strict a skip fails.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
here=$root/scripts/install
strict=0
[ "${1:-}" != --strict ] || strict=1
[ "$(uname -s)" = Linux ] || { echo "n/a: podrelay installs on Linux alone ($(uname -s))"; exit 0; }
work=$root/target/install-podrelay-test.$$
pids=''
cleanup() {
    for p in $pids; do kill "$p" 2> /dev/null; done
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir -p "$work/home" "$work/m/good" || exit 71
n=0
ok() { n=$((n + 1)); echo "ok $n $*"; }
fail() {
    echo "FAIL: $*" >&2
    [ ! -f "$work/out" ] || sed 's/^/  | /' "$work/out" >&2
    exit 1
}
skip() {
    echo "skip: $*"
    [ "$strict" = 0 ] || fail "a skip with --strict: $*"
}
expect() { grep -E -q -e "$1" "$work/out" || fail "$2: no line matches '$1'"; }
sum() { if command -v sha256sum > /dev/null 2>&1; then sha256sum < "$1"; else shasum -a 256 < "$1"; fi | cut -d ' ' -f 1; }

# The assets: both Linux targets, as the release makes them.
real=${PODRELAY:-$root/target/release/podrelay}
version=9.9.9-test
# shellcheck disable=SC2016 # the stub expands its own argument at its run.
fake() { # FILE VERSION
    printf '#!/bin/sh\ncase ${1:-} in\n--version) echo "podrelay %s" ;;\nprint-unit) echo "[Service]"; echo "ExecStart=/usr/local/bin/podrelay serve" ;;\n*) exit 2 ;;\nesac\n' "$2" > "$1"
    head -c 65536 /dev/zero | tr '\0' '#' >> "$1"
    chmod 0755 "$1"
}
case $(uname -m) in aarch64 | arm64) here_t=aarch64 other_t=x86_64 ;; *) here_t=x86_64 other_t=aarch64 ;; esac
asset=podrelay-$here_t-unknown-linux-musl other=podrelay-$other_t-unknown-linux-musl
if [ -x "$real" ] && v=$("$real" --version 2> /dev/null) && [ "${v%% *}" = podrelay ]; then
    version=${v#podrelay }
    cp "$real" "$work/m/good/$asset"
else
    real=''
    fake "$work/m/good/$asset" "$version"
fi
fake "$work/m/good/$other" "$version"
python3 -I "$here/pins.py" sums "$work/m/good" "$asset" "$other" > /dev/null || fail "pins.py sums"
installer=$work/podrelay-install.sh
python3 -I "$here/pins.py" stamp "$here/podrelay.sh" --version "$version" --assets "$work/m/good" --out "$installer" > /dev/null ||
    fail "pins.py stamp"

python3 -I "$here/mirror.py" "$work/m" "$work/port" "$work/log" > /dev/null 2> "$work/serve.err" &
pids=$!
i=0
while [ ! -s "$work/port" ]; do
    i=$((i + 1))
    [ "$i" -lt 100 ] || fail "the mirror does not start"
    sleep 0.1
done
mirror=http://127.0.0.1:$(cat "$work/port")/good

# run [ENV...] -- ARG...: the installer with a clean environment.
run() {
    envs=''
    while [ "$1" != -- ]; do envs="$envs $1"; shift; done
    shift
    # shellcheck disable=SC2086 # envs is a list of words.
    env -i PATH="$PATH" HOME="$work/home" PODRELAY_MIRROR="$mirror" $envs sh "$installer" "$@" > "$work/out" 2>&1
}
# The text rules of a command line: printable ASCII and no id of a work entry.
text_rules() {
    if LC_ALL=C grep -n "$(printf '[^\t -~]')" "$work/out" > /dev/null; then fail "a byte that is not printable ASCII in the output"; fi
    if grep -E -q '(^|[^A-Za-z])(T-[0-9]{3}|C[0-9]{3})([^0-9]|$)' "$work/out"; then fail "an id of a work entry in the output"; fi
}

# The tree copy has no pins and refuses.
python3 -I "$here/pins.py" check "$here/podrelay.sh" > "$work/out" 2>&1 || fail "pins.py check of the tree copy"
env -i PATH="$PATH" HOME="$work/home" sh "$here/podrelay.sh" --prefix "$work/p-tree" > "$work/out" 2>&1 && fail "the tree copy installs"
expect 'has no pins of a release' "the tree copy refuses"
ok "the tree copy of podrelay.sh refuses to install"

# A first run installs the asset of this host, a second changes nothing.
p=$work/p1
run -- --prefix "$p" || fail "the first run"
text_rules
expect "installed $p/podrelay \\($asset," "the first run names the asset"
expect 'self-check: podrelay print-unit: ok' "the self-check"
[ "$(sum "$p/podrelay")" = "$(sum "$work/m/good/$asset")" ] || fail "$p/podrelay is not $asset"
[ "$("$p/podrelay" --version)" = "podrelay $version" ] || fail "the version of the installed podrelay"
run -- --prefix "$p" || fail "the second run"
text_rules
expect 'is already installed' "the second run"
ok "first run: $asset and its self-check; second run: already installed"

# A target with no asset is refused, and nothing is written.
for t in x86_64-apple-darwin aarch64-pc-windows-msvc; do
    run PODRELAY_TARGET=$t -- --prefix "$work/p-$t" && fail "the target $t installs"
    text_rules
    [ ! -e "$work/p-$t/podrelay" ] || fail "the target $t wrote a file"
done
ok "a target with no asset (macOS, Windows) is refused"

# The offline bundle, as the release makes it.
python3 -I "$here/pins.py" bundle "$work/podrelay-$version.tar.gz" "podrelay-$version" \
    "$installer" "$work/m/good/$asset" "$work/m/good/$other" > /dev/null || fail "pins.py bundle"
run -- --offline "$work/podrelay-$version.tar.gz" --prefix "$work/p-off" || fail "the offline run"
text_rules
[ "$(sum "$work/p-off/podrelay")" = "$(sum "$work/m/good/$asset")" ] || fail "the offline podrelay is not $asset"
ok "offline: the bundle installs the same file"

# The labs of podlab: the install in each.
podlab=${PODLAB:-$root/target/release/podlab}
if [ -x "$podlab" ]; then
    for prof in small-tmp noexec-tmp inherited-fds no-proc no-passwd-entry ro-etc-ssl; do
        p=$work/p-lab-$prof
        env -i PATH="$PATH" HOME="$work/home" PODRELAY_MIRROR="$mirror" "$podlab" run "$prof" -- \
            sh "$installer" --prefix "$p" > "$work/out" 2>&1
        rc=$?
        if [ "$rc" = 125 ]; then skip "labs: this host cannot hold $prof"; continue; fi
        [ "$rc" = 0 ] || fail "the install in $prof"
        text_rules
        [ -x "$p/podrelay" ] || fail "no podrelay in $prof"
        ok "labs: $prof: the install"
    done
else
    skip "labs: no podlab binary (build it, or give PODLAB)"
fi
[ -n "$real" ] || skip "no podrelay binary: the assets are programs of sh (build it, or give PODRELAY)"
echo "install-podrelay-test: $n passed"
