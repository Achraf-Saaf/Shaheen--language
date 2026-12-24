#!/usr/bin/env bash
# Fail if any workflow file exists under a nested .github/workflows directory.
# GitHub only reads workflows from .github/workflows at the repository root.
set -euo pipefail

files="$(find . -type f \( -name '*.yml' -o -name '*.yaml' \) \
  -path '*/.github/workflows/*' \
  ! -path './.github/workflows/*' \
  ! -path './.git/*' \
  ! -path '*/.git/*' \
  ! -path '*/node_modules/*' \
  -print 2>/dev/null || true)"

if [ -n "$files" ]; then
  echo "Nested workflow files found. GitHub only reads .github/workflows at the repository root:" >&2
  echo "$files" >&2
  exit 1
fi

echo "No nested workflow files found."
