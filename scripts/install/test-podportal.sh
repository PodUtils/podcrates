#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The test of the installer of podportal (scripts/install/podportal.sh):
# scripts/install/test-daemon.sh with its name.
#
#   sh scripts/install/test-podportal.sh [--strict]
exec sh "$(dirname "$0")/test-daemon.sh" podportal "$@"
