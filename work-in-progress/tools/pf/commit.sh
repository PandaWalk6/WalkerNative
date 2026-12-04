#!/bin/bash
# commit.sh <message file> <path>[=tags] ...   Stages each path's content (the working file, or HEAD plus only the
# hunks with those tags, via split.py) into the index without touching the working tree, then commits the index.
set -e
P="$(cd "$(dirname "$0")" && pwd)"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-picfix/source
msg="$1"; shift
for spec in "$@"; do
  path="${spec%%=*}"
  if [ "$spec" != "$path" ]; then
    tags="${spec#*=}"
    python "$P/split.py" . "$path" "$path" "$P/stage.tmp" "$tags" > /dev/null
    sha=$(git hash-object -w "$P/stage.tmp")
  else
    sha=$(git hash-object -w "$path")
  fi
  git update-index --cacheinfo "100644,$sha,$path"
done
git commit -q -F "$msg"
git log --oneline -1
git diff --cached --stat | tail -1
