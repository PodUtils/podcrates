#!/bin/sh
# Each test gets EOF. A test that reads stdin must leave the next test in the list.
set -eu
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
printf '%s\n' '#!/bin/sh' 'cat >/dev/null' > "$dir/read"
printf '%s\n' '#!/bin/sh' 'touch "$RUNNER_TEMP/ran"' 'exit 7' > "$dir/fail"
chmod +x "$dir/read" "$dir/fail"
zstd -q --rm "$dir/read" "$dir/fail"
printf '%s %s\n' "$dir" "$dir/read" "$dir" "$dir/fail" > "$dir/all.txt"
if RUNNER_TEMP=$dir sh scripts/ci/cross-run.sh 1 1; then exit 1; fi
test -f "$dir/ran"
test ! -e "$dir/read" && test ! -e "$dir/fail"
