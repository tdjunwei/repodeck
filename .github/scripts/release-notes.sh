#!/usr/bin/env bash
# Print a version's section of CHANGELOG.md, for the release page: release-notes.sh 0.4.5
# Wrapped lines are joined, because GitHub shows every line break in a release.
set -euo pipefail
version="${1#v}"
notes=$(awk -v version="$version" '
  function flush() { if (text != "") print text; text = "" }
  /^## / { flush(); if (found) exit; found = ($2 == version); next }
  !found { next }
  /^$/ { flush(); print ""; next }
  /^(#|- )/ { flush(); text = $0; next }
  { sub(/^ +/, ""); text = (text == "" ? $0 : text " " $0) }
  END { flush() }
' "$(dirname "$0")/../../CHANGELOG.md")
if [ -z "${notes//[[:space:]]/}" ]; then
  echo "CHANGELOG.md has no notes for $version" >&2
  exit 1
fi
printf '%s\n' "$notes" | sed '/./,$!d'
