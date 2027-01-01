#!/bin/sh
# The sampler must report a write error when the output device is full.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cc -O2 scripts/measure-start.c -o "$work/measure"
for program in podportal podrelay podlab pod-release pod-trial pod-harness \
    pod-services-watch pod-todo pod-fake-github pod-fake-githome
do
    ln -s /bin/true "$work/$program"
done
cd "$work"
if ./measure . > /dev/full 2> error; then
    echo 'The sampler accepted a failed write.' >&2
    exit 1
fi
grep -Fxq 'cannot write the samples' error
