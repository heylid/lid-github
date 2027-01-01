#!/usr/bin/env bash
# Checks that wit/hooks/hooks.wit vendored here is identical to lid-extensions' copy:
# lid-extensions owns the interface and this repository vendors it unchanged. Needs `gh`
# with read access to heylid/lid-extensions.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
repo=heylid/lid-extensions
ref=main
echo "comparing wit/hooks/hooks.wit with $repo@$ref"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
gh api -H "Accept: application/vnd.github.raw" "repos/$repo/contents/wit/hooks/hooks.wit?ref=$ref" > "$tmp/hooks.wit"
if ! diff -u "$tmp/hooks.wit" "$root/wit/hooks/hooks.wit"; then
  echo "error: wit/hooks/hooks.wit differs from $repo@$ref's; copy it again (and update wit/README.md)" >&2
  exit 1
fi
echo "wit/hooks/hooks.wit is identical"
