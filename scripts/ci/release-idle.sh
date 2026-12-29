#!/bin/sh
# Exit 1 when a release of a public project of the owner waits or runs: all
# projects share the machines. It looks one time, because a wait holds a
# machine; bot-queue.yml starts the run again later. A read that fails
# counts as "no release": a fault of the API must not stop a check.
set -eu
repos=$(gh api --paginate "orgs/$GITHUB_REPOSITORY_OWNER/repos?type=public&per_page=100" \
    --jq '.[] | select(.archived == false) | .full_name') || {
    echo "::warning::the list of the projects did not come: no look for a release"
    exit 0
}
for repo in $repos; do
    for status in queued in_progress; do
        ids=$(gh api --paginate "repos/$repo/actions/runs?status=$status&per_page=100" \
            --jq '.workflow_runs[] | select(([.name, .path] | join(" ")) | test("release"; "i")) | .id') || {
            echo "::warning::the $status runs of $repo did not come"
            continue
        }
        [ -z "$ids" ] || { echo "a release of $repo is $status"; exit 1; }
    done
done
echo "no release waits or runs"