#!/usr/bin/env bash
# Prints `code=false` when a pull request changes only texts and the website that no crate reads,
# `code=true` in every other case and whenever in doubt. Used by .github/actions/needs-build.
# Needs the merge commit of the pull request checked out with its parent (fetch-depth: 2).
#
# Runs on main are never shortened: a green main must mean that all of main was tested.
#
# Usage: needs-build.sh             in a workflow
#        needs-build.sh <file>...   as if a pull request had changed these files
set -uo pipefail
cd "$(dirname "$0")/../.."

yes() { echo "needs a build: $1" >&2; echo "code=true"; exit 0; }

if [ $# -gt 0 ]; then
  files=$(printf '%s\n' "$@")
else
  [ "${GITHUB_EVENT_NAME:-}" = pull_request ] || yes "not a pull request"
  # --no-renames: a file moved out of the code counts at its old place too.
  files=$(git diff --name-only --no-renames HEAD^1 HEAD) || yes "no parent commit to compare with"
  [ -n "$files" ] || yes "no changed files"
fi

# Is the text in a line of a crate's code that is not a comment?
named() {
  local hits
  hits=$(grep -rhF --include='*.rs' --include='*.toml' -- "$1" crates)
  grep -qvE '^[[:space:]]*(//|#[^[])' <<< "$hits" && [ -n "$hits" ]
}

while IFS= read -r f; do
  case "$f" in
    site/*) continue ;;
    docs/*.md | *.md) ;;
    *) yes "$f" ;;
  esac
  case "$f" in
    */*) case "$f" in docs/* | .github/*) ;; *) yes "$f" ;; esac ;;
  esac
  # Some tests read the docs (`include_str!`, docs/releases as a folder): a text whose name, or whose
  # folder's name in quotes, stands in a crate is code.
  named "$(basename "$f")" && yes "$f is named in a crate"
  dir=$(dirname "$f")
  while [ "$dir" != . ] && [ "$dir" != docs ] && [ "$dir" != .github ]; do
    named "\"$(basename "$dir")\"" && yes "$f: its folder is named in a crate"
    dir=$(dirname "$dir")
  done
done <<< "$files"
echo "only texts and the website changed" >&2
echo "code=false"
