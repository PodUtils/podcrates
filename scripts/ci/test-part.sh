#!/bin/sh
# Cargo sets the working directory and the environment of each test.
set -eu
limit=$1
shift
name=${1##*/}
sum=$(printf %s "${name%-*}" | cksum)
[ "$((${sum%% *} % 2 + 1))" = "$TEST_PART" ] || exit 0
exec sh "$(dirname "$0")/limit.sh" "$limit" "$@"
