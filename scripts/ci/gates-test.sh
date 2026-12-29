#!/bin/sh
# The test of full-ci.sh, release-idle.sh and bot-queue.sh with a gh that
# reads files: the path of a request names the file, with each other
# character as "_". A request with no file fails, as a fault of the API does.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin"
cat > "$work/bin/gh" <<'EOF'
#!/bin/sh
shift
post=
jq=.
while [ "$#" -gt 0 ]; do
    case $1 in
        --paginate) ;;
        -X) post=1; shift ;;
        --jq) jq=$2; shift ;;
        *) path=$1 ;;
    esac
    shift
done
if [ -n "$post" ]; then echo "$path" >> "$FAKE/posts"; exit 0; fi
file=$FAKE/$(printf %s "${path%%\?*}" | tr -c 'a-zA-Z0-9.-' _)
case $path in *status=in_progress*) file=$file.in_progress ;; esac
[ -f "$file" ] || { echo "no answer: $path" >&2; exit 1; }
jq -r "$jq" "$file"
EOF
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH" GITHUB_REPOSITORY=o/r GITHUB_REPOSITORY_OWNER=o FAKE="$work/a"
sha=0123456789012345678901234567890123456789

new() { rm -rf "$FAKE"; mkdir "$FAKE"; }
put() { printf '%s' "$2" > "$FAKE/$1"; }
expect() {
    want=$1
    name=$2
    shift 2
    rc=0
    "$@" > "$work/out" 2>&1 || rc=$?
    [ "$rc" = "$want" ] || { cat "$work/out"; echo "gates-test: $name: exit $rc, not $want"; exit 1; }
}
runs() { put repos_o_r_actions_workflows_ci.yml_runs "{\"workflow_runs\":[$1]}"; }
run() { printf '{"id":%s,"event":"%s","status":"%s","conclusion":"%s"}' "$@"; }
jobs() { put "repos_o_r_actions_runs_$1_jobs" "{\"jobs\":[$2]}"; }
all='{"name":"all","conclusion":"success"}'
part="$all,{\"name\":\"static\",\"conclusion\":\"skipped\"}"

full() { expect "$1" "$2" sh "$here/full-ci.sh" "$sha"; }
new; full 1 "the API fails"
runs ""; full 1 "no run"
runs "$(run 1 push completed success)"; jobs 1 "$all"; full 0 "a full run"
jobs 1 "$part"; full 1 "a run that left a job out"
jobs 1 '{"name":"lint","conclusion":"success"}'; full 1 "a run without the job all"
jobs 2 "$all"
runs "$(run 2 workflow_dispatch completed success),$(run 1 push completed success)"; jobs 1 "$part"
full 0 "a full run by hand after a push"
runs "$(run 3 workflow_dispatch completed cancelled),$(run 2 push completed success)"; full 1 "the newest run is cancelled"
runs "$(run 3 workflow_dispatch in_progress null),$(run 1 push completed success)"; full 1 "the full run is not at its end"
runs "$(run 2 pull_request completed success)"; full 1 "only the run of a pull request"

idle() { expect "$1" "$2" sh "$here/release-idle.sh"; }
new; idle 0 "the API fails"
put orgs_o_repos '[{"full_name":"o/r","archived":false},{"full_name":"o/s","archived":false},{"full_name":"o/old","archived":true}]'
idle 0 "the lists of the runs fail"
none='{"workflow_runs":[]}'
for r in r s; do put "repos_o_${r}_actions_runs" "$none"; put "repos_o_${r}_actions_runs.in_progress" "$none"; done
idle 0 "no release"
put repos_o_s_actions_runs.in_progress '{"workflow_runs":[{"id":1,"name":"ci","path":".github/workflows/ci.yml"}]}'
idle 0 "another workflow"
release='{"workflow_runs":[{"id":1,"name":"release","path":".github/workflows/release.yml"}]}'
put repos_o_s_actions_runs.in_progress "$release"
idle 1 "a release of another project"

queue() { : > "$FAKE/posts"; expect 0 "$1" sh "$here/bot-queue.sh"; printf %s "$2" | cmp -s - "$FAKE/posts" || { echo "gates-test: $1"; exit 1; }; }
put repos_o_r_pulls "[{\"user\":{\"type\":\"Bot\"},\"head\":{\"sha\":\"$sha\"}}]"
runs "$(run 7 pull_request completed failure)"
jobs 7 '{"name":"plan","conclusion":"failure","steps":[{"number":3,"name":"No release runs","conclusion":"failure"}]}'
queue "a release still runs" ""
put repos_o_s_actions_runs.in_progress "$none"
queue "a run that was put off starts again" "repos/o/r/actions/runs/7/rerun
"
jobs 7 '{"name":"plan","conclusion":"success","steps":[{"number":3,"name":"No release runs","conclusion":"success"}]}'
queue "a run that failed for another reason stays" ""
put repos_o_r_pulls "[{\"user\":{\"type\":\"User\"},\"head\":{\"sha\":\"$sha\"}}]"
queue "the pull request of a person" ""
echo "gates-test: passed"