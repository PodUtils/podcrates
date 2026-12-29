#!/bin/sh
# A release in another public project uses the same runner pool.
set -eu
busy() {
    list=$(gh api --paginate "orgs/$GITHUB_REPOSITORY_OWNER/repos?type=public&per_page=100" \
        --jq '.[] | select(.archived == false) | .full_name') || return 0
    [ -n "$list" ] || return 0
    for repo in $list; do
        for status in queued in_progress; do
            ids=$(gh api --paginate "repos/$repo/actions/runs?status=$status&per_page=100" \
                --jq '.workflow_runs[] | select(([.name, .path] | join(" ")) | test("release"; "i")) | .id') || return 0
            [ -z "$ids" ] || return 0
        done
    done
    return 1
}
while busy; do
    echo "Waiting for the public release queues."
    sleep 300
done
