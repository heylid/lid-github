#!/usr/bin/env bash
# Tests git-setup.sh in a scratch HOME: unset, idempotent, changed name, a foreign setting.
set -euo pipefail
cd "$(dirname "$0")/.."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_NOSYSTEM=1

# The script is a template; fill it in the way Lid does ('' quoting for POSIX sh).
render() {
  sed -e "s/{{params.git_name | shell}}/'$1'/" -e "s/{{params.git_email | shell}}/'$2'/" scripts/git-setup.sh > "$tmp/run.sh"
}
fresh() { export HOME="$tmp/h$1"; mkdir -p "$HOME"; }
get() { git config --global --get "$1"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

fresh 1
render "Ada L" "ada@example.com"
bash "$tmp/run.sh"
bash "$tmp/run.sh"
[ "$(get user.name)" = "Ada L" ] || fail name
[ "$(get user.email)" = "ada@example.com" ] || fail email
[ "$(get credential.helper)" = store ] || fail helper
[ "$(get lid.owner)" = lid-github ] || fail owner
[ "$(git config --global --get-all user.name | wc -l)" = 1 ] || fail "duplicate values"

render "Grace H" "grace@example.com"
bash "$tmp/run.sh"
[ "$(get user.name)" = "Grace H" ] || fail "changed name not applied"

fresh 2
git config --global user.name "Someone Else"
if bash "$tmp/run.sh" 2> "$tmp/err"; then fail "ran over a foreign user.name"; fi
grep -q "user.name is already set by something else" "$tmp/err" || fail "message"
[ "$(get user.name)" = "Someone Else" ] || fail "foreign value changed"
git config --global --get lid.owner && fail "marker set on failure"

fresh 3
git config --global --add credential.helper cache
git config --global --add credential.helper osxkeychain
if bash "$tmp/run.sh" 2> /dev/null; then fail "ran over foreign helpers"; fi

echo "git-setup tests passed"

scripts/test-setup-guide.sh

python3 -I scripts/test-hooks.py
