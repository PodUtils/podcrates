#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The installer of podportal, the server of pod-portal (docs/install.md).
# A release publishes it as podportal-install.sh, with the core inline and the
# pins of the release (scripts/install/pins.py stamp). This copy of the tree
# has no pins: it refuses to install.
#
#   sh podportal-install.sh [--prefix DIR] [--dry-run] [--offline FILE]
INST_NAME=podportal
INST_ENV=PODPORTAL
INST_REPO=PodUtils/podcrates

# BEGIN PINS (scripts/install/pins.py writes this block; do not edit it)
INST_VERSION=""
INST_TARGETS=""
# END PINS

# BEGIN CORE (scripts/install/pins.py puts scripts/install/core.sh here)
# shellcheck source=scripts/install/core.sh
. "$(dirname "$0")/core.sh"
# shellcheck source=scripts/install/core-net.sh
. "$(dirname "$0")/core-net.sh"
# END CORE

# The self-check: the check of an owner file that is not there, with no
# network and no secret.
inst_selfcheck() {
    if "$1/podportal$inst_exe" check-owner "$1/no-owner-file" 2> /dev/null | grep -q '^owner_file_missing$'; then
        inst_say "self-check: podportal check-owner: ok"
        return 0
    fi
    "$1/podportal$inst_exe" check-owner "$1/no-owner-file" 2>&1 | tail -n 5 >&2
    return 1
}

inst_main "$@"
