#!/usr/bin/env bash
# Watch the GitHub Actions runs of one commit to completion.
#
# Usage:
#   gh-watch.sh <sha>    the runs of that commit, all workflows and events
#
# Env:
#   GH_REPO         owner/repo; else resolved by gh from the current directory
#   POLL            seconds between polls                    (default 30)
#   CHECKPOINT      seconds before a status exit             (default 1800)
#   APPEAR_TIMEOUT  seconds to wait for a first run          (default 120)
#
# First line of output: "runs=<id,id,...> sha=<sha> url=<web url of the first run>"
#
# Exit codes:
#   0  every run passed             "FINAL <sha> passed (<counts>)"
#   1  a run did not pass           "FINAL <sha> <conclusion> (<counts>)" + tail of each failed run's log
#   2  no run appeared within APPEAR_TIMEOUT -> "NORUNS <sha> ..."
#   3  checkpoint reached, runs still going   -> "STATUS ..."; rerun with the same sha
#   4  no repository resolved
set -u

sha=${1:?commit sha}
poll=${POLL:-30}
checkpoint=${CHECKPOINT:-1800}
appear_timeout=${APPEAR_TIMEOUT:-120}

repo=${GH_REPO:-$(gh repo view --json nameWithOwner -q .nameWithOwner 2>/dev/null)}
[ -n "$repo" ] || { echo "no repo: set GH_REPO or run inside a clone"; exit 4; }
short=${sha:0:12}

# stdout: "<state>|<counts>|<failed run ids>|<all run ids>|<first run url>"
# state is pending, passed, or the first non-passing conclusion. Only the newest
# run per workflow and event counts, so a run superseded by a manual re-trigger
# does not keep the commit red.
summarize() {
  python3 -c '
import json, sys, collections
runs = json.load(sys.stdin).get("workflow_runs", [])
newest = {}
for r in runs:
    key = (r["workflow_id"], r["event"])
    if key not in newest or r["id"] > newest[key]["id"]:
        newest[key] = r
runs = sorted(newest.values(), key=lambda r: r["id"])
ok = {"success", "skipped", "neutral"}
counts = collections.Counter(r["conclusion"] or r["status"] for r in runs)
failed = [r for r in runs if r["status"] == "completed" and r["conclusion"] not in ok]
if not runs or any(r["status"] != "completed" for r in runs):
    state = "pending"
elif failed:
    state = failed[0]["conclusion"]
else:
    state = "passed"
print("|".join([state,
                " ".join(f"{k}={v}" for k, v in sorted(counts.items())),
                " ".join(str(r["id"]) for r in failed),
                ",".join(str(r["id"]) for r in runs),
                runs[0]["html_url"] if runs else ""]))
'
}

fetch() { gh api "repos/$repo/actions/runs?head_sha=$sha&per_page=100" 2>/dev/null; }

# Wait for the first run; a push creates its runs within seconds.
waited=0
while :; do
  IFS='|' read -r state counts failed ids url <<<"$(fetch | summarize)"
  [ -n "$ids" ] && break
  [ "$waited" -ge "$appear_timeout" ] && { echo "NORUNS $short: no Actions run on $repo after ${appear_timeout}s"; exit 2; }
  sleep 10; waited=$((waited + 10))
done
echo "runs=$ids sha=$sha url=$url"

start=$(date +%s)
settled=
while :; do
  json=$(fetch) || { sleep "$poll"; continue; }
  IFS='|' read -r state counts failed ids url <<<"$(printf '%s' "$json" | summarize)"

  # A final state counts only when two polls in a row agree on it and on the run
  # set: a pull_request run can be created after the push runs have finished.
  if [ "$state" != pending ]; then
    if [ "$settled" = "$state|$ids" ]; then
      echo "FINAL $short $state ($counts)"
      [ "$state" = passed ] && exit 0
      for id in $failed; do
        echo "--- FAILED run $id https://github.com/$repo/actions/runs/$id"
        gh run view "$id" --repo "$repo" --log-failed 2>&1 | tail -n 60
      done
      exit 1
    fi
    settled="$state|$ids"
  else
    settled=
  fi

  if [ $(( $(date +%s) - start )) -ge "$checkpoint" ]; then
    echo "STATUS $short $state ($counts) after ${checkpoint}s; rerun: gh-watch.sh $sha"
    exit 3
  fi
  sleep "$poll"
done
