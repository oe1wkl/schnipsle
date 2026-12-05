#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Says whether a change needs the CI's builds and tests: prints `code=true`, or
# `code=false` when every file changed from the merge base of BASE and HEAD to
# HEAD is documentation that nothing builds, tests or ships. Used by the
# `changes` job in .github/workflows/ci.yml.
# Usage: scripts/ci-changes.sh BASE [HEAD]   e.g. scripts/ci-changes.sh origin/main
set -uo pipefail

base=${1:-}
head=${2:-HEAD}

# Documentation: docs/ except docs/manual/ (a vault the app carries, checked by
# tests), and Markdown at the top of the repository or in .github/ (CHANGELOG.md
# is read only by release.yml). Anything else counts as code.
is_doc() {
  case "$1" in
    docs/manual/*) return 1 ;;
    docs/*) return 0 ;;
    .github/*.md) return 0 ;;
    */*) return 1 ;;
    *.md) return 0 ;;
    *) return 1 ;;
  esac
}

code() {
  echo "$1" >&2
  echo code=true
  exit 0
}

# A new branch (no commit before it) or no base at all: run everything.
if [[ -z "$base" || "$base" =~ ^0+$ ]]; then code "No base to compare with."; fi

list=$(mktemp)
trap 'rm -f "$list"' EXIT
# No rename detection: it needs the files' contents, and a rename shows both paths.
if ! git diff --name-only --no-renames -z "$base...$head" >"$list"; then
  code "Cannot compare $base with $head."
fi
if [[ ! -s "$list" ]]; then code "No files changed."; fi

while IFS= read -r -d '' path; do
  if ! is_doc "$path"; then code "Not documentation: $path"; fi
done <"$list"

echo "Documentation only: builds and tests are skipped." >&2
echo code=false
