#!/usr/bin/env bash
# Tells Claude, on each of Alex's messages, when the cloud has pushed work that main doesn't have
# yet. Only on Alex's PC: a cloud session works on its own branch and never merges. Fetches at most
# every 10 minutes; stays silent on any failure (no network, no git).
[ "$CLAUDE_CODE_REMOTE" = "true" ] && exit 0
{
  cd "$CLAUDE_PROJECT_DIR" || exit 0
  stamp="$(git rev-parse --git-dir)/cloud-check-stamp"
  now=$(date +%s)
  last=$(cat "$stamp" 2>/dev/null || echo 0)
  if [ $((now - last)) -ge 600 ]; then
    timeout 15 git fetch --quiet --prune origin && echo "$now" > "$stamp"
  fi
  behind=$(git rev-list --count main..origin/main)
  branches=$(git branch -r --no-merged main | grep -v HEAD | sed 's/^ *//' | tr '\n' ' ')
  if [ "$behind" != "0" ] || [ -n "$branches" ]; then
    echo "New work from the cloud on GitHub (origin/main ahead by $behind; unmerged branches: ${branches:-none})."
    echo "Before anything else: bring it into main (cloud branches only if their CI passed), run packaging/update-dev.ps1 -NoPull, and tell Alex what arrived."
  fi
} 2>/dev/null
exit 0
