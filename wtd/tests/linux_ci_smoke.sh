#!/usr/bin/env bash
set -euo pipefail

: "${SHAHIN_LLVM_PREFIX:?SHAHIN_LLVM_PREFIX must be set}"

[ -x "$SHAHIN_LLVM_PREFIX/bin/llc" ] || {
    echo "missing LLVM tool: $SHAHIN_LLVM_PREFIX/bin/llc" >&2
    exit 1
}

"$SHAHIN_LLVM_PREFIX/bin/llc" --version >/dev/null
echo "LLVM 18 llc resolves"

cargo check --all-targets
echo "cargo check --all-targets passed"

cargo xtask certify --fast
echo "cargo xtask certify --fast passed"
