#!/bin/sh
set -eu
parts=$1
part=$2
test -s "$RUNNER_TEMP/all.txt"
python3 -I scripts/ci/test-shard.py --self-test
python3 -I scripts/ci/test-shard.py "$parts" "$part" "$RUNNER_TEMP/all.txt" > "$RUNNER_TEMP/tests.txt"
failed=0
root=$PWD
target=${CARGO_TARGET_DIR:-target}
case $target in /*) ;; *) target=$root/$target ;; esac
while read -r dir exe; do
  case $exe in /*) ;; *) exe=$target/$exe ;; esac
  echo "== ${dir##*/} $exe"
  if [ -f "$exe.zst" ]; then
    zstd -qdf -- "$exe.zst"
  fi
  (cd "$dir" && sh "$root/scripts/ci/limit.sh" 2700 "$exe" < /dev/null) || failed=$((failed + 1))
  if [ -f "$exe.zst" ]; then rm -- "$exe"; fi
done < "$RUNNER_TEMP/tests.txt"
echo "test binaries that failed: $failed"
test "$failed" -eq 0
