#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The test of the installer of one daemon of Linux (scripts/install/NAME.sh)
# as a release stamps it, against the mirror of scripts/install/mirror.py.
# The core has its own test (scripts/install/test.sh): this one tests what is
# of the daemon: the assets of Linux, its self-check, a target that has no
# asset, the offline bundle and the labs of podlab. No network.
#
#   sh scripts/install/test-daemon.sh podrelay|podportal [--strict]
#
# PODRELAY or PODPORTAL is the binary of the assets (default:
# target/release/NAME; else a program of sh). PODLAB is the podlab binary of
# the labs (default: target/release/podlab). A lab that this host cannot hold
# is a skip; with --strict a skip fails.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
here=$root/scripts/install
name=${1:-}
# The variable of the binary, which also starts the variables of the
# installer, and the command of its self-check.
case $name in
podrelay) var=PODRELAY selfcheck='podrelay print-unit' given=${PODRELAY:-} ;;
podportal) var=PODPORTAL selfcheck='podportal check-owner' given=${PODPORTAL:-} ;;
*) echo "usage: test-daemon.sh podrelay|podportal [--strict]" >&2; exit 64 ;;
esac
strict=0
[ "${2:-}" != --strict ] || strict=1
[ "$(uname -s)" = Linux ] || { echo "n/a: $name installs on Linux alone ($(uname -s))"; exit 0; }
work=$root/target/install-$name-test.$$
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
real=${given:-$root/target/release/$name}
version=9.9.9-test
# shellcheck disable=SC2016 # the stub expands its own argument at its run.
fake() { # FILE VERSION
    printf '#!/bin/sh\ncase ${1:-} in\n--version) echo "%s %s" ;;\nprint-unit) echo "[Service]"; echo "ExecStart=/usr/local/bin/podrelay serve" ;;\ncheck-owner) echo owner_file_missing; exit 66 ;;\n*) exit 2 ;;\nesac\n' "$name" "$2" > "$1"
    head -c 65536 /dev/zero | tr '\0' '#' >> "$1"
    chmod 0755 "$1"
}
case $(uname -m) in aarch64 | arm64) here_t=aarch64 other_t=x86_64 ;; *) here_t=x86_64 other_t=aarch64 ;; esac
asset=$name-$here_t-unknown-linux-musl other=$name-$other_t-unknown-linux-musl
if [ -x "$real" ] && v=$("$real" --version 2> /dev/null) && [ "${v%% *}" = "$name" ]; then
    version=${v#"$name" }
    cp "$real" "$work/m/good/$asset"
else
    real=''
    fake "$work/m/good/$asset" "$version"
fi
fake "$work/m/good/$other" "$version"
python3 -I "$here/pins.py" sums "$work/m/good" "$asset" "$other" > /dev/null || fail "pins.py sums"
installer=$work/$name-install.sh
python3 -I "$here/pins.py" stamp "$here/$name.sh" --version "$version" --assets "$work/m/good" --out "$installer" > /dev/null ||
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
    env -i PATH="$PATH" HOME="$work/home" "$var"_MIRROR="$mirror" $envs sh "$installer" "$@" > "$work/out" 2>&1
}
# The text rules of a command line: printable ASCII and no id of a work entry.
text_rules() {
    if LC_ALL=C grep -n "$(printf '[^\t -~]')" "$work/out" > /dev/null; then fail "a byte that is not printable ASCII in the output"; fi
    if grep -E -q '(^|[^A-Za-z])(T-[0-9]{3}|C[0-9]{3})([^0-9]|$)' "$work/out"; then fail "an id of a work entry in the output"; fi
}

# The tree copy has no pins and refuses.
python3 -I "$here/pins.py" check "$here/$name.sh" > "$work/out" 2>&1 || fail "pins.py check of the tree copy"
env -i PATH="$PATH" HOME="$work/home" sh "$here/$name.sh" --prefix "$work/p-tree" > "$work/out" 2>&1 && fail "the tree copy installs"
expect 'has no pins of a release' "the tree copy refuses"
ok "the tree copy of $name.sh refuses to install"

# A first run installs the asset of this host, a second changes nothing.
p=$work/p1
run -- --prefix "$p" || fail "the first run"
text_rules
expect "installed $p/$name \\($asset," "the first run names the asset"
expect "self-check: $selfcheck: ok" "the self-check"
[ "$(sum "$p/$name")" = "$(sum "$work/m/good/$asset")" ] || fail "$p/$name is not $asset"
[ "$("$p/$name" --version)" = "$name $version" ] || fail "the version of the installed $name"
run -- --prefix "$p" || fail "the second run"
text_rules
expect 'is already installed' "the second run"
ok "first run: $asset and its self-check; second run: already installed"

# A target with no asset is refused, and nothing is written.
for t in x86_64-apple-darwin aarch64-pc-windows-msvc; do
    run "$var"_TARGET=$t -- --prefix "$work/p-$t" && fail "the target $t installs"
    text_rules
    [ ! -e "$work/p-$t/$name" ] || fail "the target $t wrote a file"
done
ok "a target with no asset (macOS, Windows) is refused"

# The offline bundle, as the release makes it.
python3 -I "$here/pins.py" bundle "$work/$name-$version.tar.gz" "$name-$version" \
    "$installer" "$work/m/good/$asset" "$work/m/good/$other" > /dev/null || fail "pins.py bundle"
run -- --offline "$work/$name-$version.tar.gz" --prefix "$work/p-off" || fail "the offline run"
text_rules
[ "$(sum "$work/p-off/$name")" = "$(sum "$work/m/good/$asset")" ] || fail "the offline $name is not $asset"
ok "offline: the bundle installs the same file"

# The labs of podlab: the install in each.
podlab=${PODLAB:-$root/target/release/podlab}
if [ -x "$podlab" ]; then
    for prof in small-tmp noexec-tmp inherited-fds no-proc no-passwd-entry ro-etc-ssl; do
        p=$work/p-lab-$prof
        env -i PATH="$PATH" HOME="$work/home" "$var"_MIRROR="$mirror" "$podlab" run "$prof" -- \
            sh "$installer" --prefix "$p" > "$work/out" 2>&1
        rc=$?
        if [ "$rc" = 125 ]; then skip "labs: this host cannot hold $prof"; continue; fi
        [ "$rc" = 0 ] || fail "the install in $prof"
        text_rules
        [ -x "$p/$name" ] || fail "no $name in $prof"
        ok "labs: $prof: the install"
    done
else
    skip "labs: no podlab binary (build it, or give PODLAB)"
fi
[ -n "$real" ] || skip "no $name binary: the assets are programs of sh (build it, or give $var)"
echo "install-$name-test: $n passed"
