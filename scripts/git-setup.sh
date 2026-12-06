#!/usr/bin/env bash
# Runs on every boot, so running it twice changes nothing.
#
# It sets git's credential helper, user.name and user.email only when each is unset, or when
# an earlier run of this script set them (git's `lid.owner` is our marker). Anything else was
# set by something else, and the script fails rather than change it. The marker is the same
# for every instance: a profile attaches at most one GitHub instance.
set -euo pipefail

owner=lid-github
name={{params.git_name | shell}}
email={{params.git_email | shell}}

ours=false
if [ "$(git config --global --get lid.owner || true)" = "$owner" ]; then
  ours=true
fi

# Check every setting before changing any.
for key in credential.helper user.name user.email; do
  if [ "$ours" = false ] && [ -n "$(git config --global --get-all "$key" || true)" ]; then
    echo "git's $key is already set by something else; not changing it" >&2
    exit 1
  fi
done

git config --global --replace-all credential.helper store
git config --global --replace-all user.name "$name"
git config --global --replace-all user.email "$email"
git config --global lid.owner "$owner"
