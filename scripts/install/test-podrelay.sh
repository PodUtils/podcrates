#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The test of the installer of podrelay (scripts/install/podrelay.sh):
# scripts/install/test-daemon.sh with its name.
#
#   sh scripts/install/test-podrelay.sh [--strict]
exec sh "$(dirname "$0")/test-daemon.sh" podrelay "$@"
