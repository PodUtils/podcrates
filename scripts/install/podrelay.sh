#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The installer of podrelay, the daemon of pod-relay-serve (docs/install.md).
# A release publishes it as podrelay-install.sh, with the core inline and the
# pins of the release (scripts/install/pins.py stamp). This copy of the tree
# has no pins: it refuses to install.
#
#   sh podrelay-install.sh [--prefix DIR] [--dry-run] [--offline FILE]
INST_NAME=podrelay
INST_ENV=PODRELAY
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

# The self-check: the unit of systemd of the daemon, with no network and no
# secret. The installer writes no unit: the operator runs print-unit.
inst_selfcheck() {
    if "$1/podrelay$inst_exe" print-unit --name selfcheck.invalid 2> /dev/null | grep -q '^ExecStart='; then
        inst_say "self-check: podrelay print-unit: ok"
        return 0
    fi
    "$1/podrelay$inst_exe" print-unit --name selfcheck.invalid 2>&1 | tail -n 5 >&2
    return 1
}

inst_main "$@"
