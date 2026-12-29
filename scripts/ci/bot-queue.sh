#!/bin/sh
# Start each ci run of a bot again that ended because a release ran (the step
# "No release runs" of ci.yml), when no release runs now. Only the newest run
# of the head of an open pull request counts, and only that step: a run that
# failed for another reason stays red.
set -eu
sh "$(dirname "$0")/release-idle.sh" || exit 0
api="repos/$GITHUB_REPOSITORY"
heads=$(gh api --paginate "$api/pulls?state=open&per_page=100" --jq '.[] | select(.user.type == "Bot") | .head.sha')
for sha in $heads; do
    id=$(gh api "$api/actions/workflows/ci.yml/runs?event=pull_request&head_sha=$sha&per_page=1" \
        --jq '.workflow_runs[] | select(.conclusion == "failure") | .id')
    [ -n "$id" ] || continue
    put_off=$(gh api "$api/actions/runs/$id/jobs?per_page=100" --jq '.jobs[] | select(.name == "plan") | .steps[]
        | select(.name == "No release runs" and .conclusion == "failure") | .number')
    [ -n "$put_off" ] || continue
    echo "start the run $id again"
    gh api -X POST "$api/actions/runs/$id/rerun"
done