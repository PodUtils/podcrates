#!/bin/sh
# Hold one Linux runner before a bot can start the matrix.
set -eu
api="repos/$GITHUB_REPOSITORY/actions/workflows/release.yml/runs"
while :; do
    busy=0
    for status in in_progress queued waiting requested pending; do
        count=$(gh api "$api?status=$status&per_page=1" --jq '.total_count')
        if [ "$count" -gt 0 ]; then busy=1; break; fi
    done
    [ "$busy" -eq 1 ] || break
    sleep 60
done
