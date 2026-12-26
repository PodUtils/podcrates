#!/bin/sh
# Check that each BINARY carries the allocator that ships (pod-alloc, T-4558):
# mimalloc with its whole secure mode, and the handler of pod-alloc that ends
# the process at a fault. The two texts are in the code of that build alone:
# the check of the end of a block is in the level 4 only. powerpc64le keeps the
# allocator of the C library.
#
#   sh scripts/check-alloc.sh BINARY...
#
# Exit 1 at the first binary without it, 2 at a usage error.
set -u
[ "$#" -gt 0 ] || { echo "usage: check-alloc.sh BINARY..." >&2; exit 2; }
for b in "$@"; do
    [ -f "$b" ] || { echo "$b: no such file" >&2; exit 2; }
    # e_machine of the ELF header: 21 is powerpc64.
    if [ "$(od -An -tu1 -j18 -N1 "$b" | tr -d ' ')" = 21 ]; then
        echo "allocator: $b: powerpc64le, the one of the C library"
        continue
    fi
    for text in 'buffer overflow in heap block' 'the memory of the program is damaged'; do
        LC_ALL=C grep -aqF "$text" "$b" || { echo "$b: not the allocator that ships: no \"$text\"" >&2; exit 1; }
    done
    echo "allocator: $b: mimalloc, secure"
done
