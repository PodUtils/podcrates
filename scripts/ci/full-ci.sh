#!/bin/sh
# The proof that a release needs: the newest ended ci run of the commit is
# green, and one green ci run of the commit ran each job. A push can leave
# jobs out (scripts/ci/select.py); a run by hand leaves none out. The run of
# a pull request is no proof of the commit: it tests a merge.
#
#   GH_TOKEN=... GITHUB_REPOSITORY=OWNER/NAME sh scripts/ci/full-ci.sh SHA
set -eu
sha=$1
api="repos/$GITHUB_REPOSITORY/actions"
runs=$(gh api "$api/workflows/ci.yml/runs?head_sha=$sha&per_page=100" \
    --jq '.workflow_runs[] | select(.event != "pull_request" and .status == "completed") | "\(.id) \(.conclusion)"')
newest=$(printf '%s\n' "$runs" | sed -n '1s/.* //p')
echo "ci at $sha: ${newest:-none}"
[ "$newest" = success ] || { echo "ci is not green at $sha"; exit 1; }
for id in $(printf '%s\n' "$runs" | sed -n 's/ success$//p'); do
    jobs=$(gh api --paginate "$api/runs/$id/jobs?per_page=100" --jq '.jobs[] | "\(.conclusion) \(.name)"')
    if printf '%s\n' "$jobs" | grep -qx 'success all' && ! printf '%s\n' "$jobs" | grep -qv '^success '; then
        echo "the run $id ran each job"
        exit 0
    fi
done
echo "each green ci run at $sha left jobs out: run 'gh workflow run ci.yml --ref main', wait for it, then start again"
exit 1