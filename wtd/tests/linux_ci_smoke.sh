#!/usr/bin/env bash
set -euo pipefail

: "${SHAHIN_LLVM_PREFIX:?SHAHIN_LLVM_PREFIX must be set}"

for tool in llc clang; do
    [ -x "$SHAHIN_LLVM_PREFIX/bin/$tool" ] || {
        echo "missing LLVM tool: $SHAHIN_LLVM_PREFIX/bin/$tool" >&2
        exit 1
    }
done

"$SHAHIN_LLVM_PREFIX/bin/llc" --version >/dev/null
"$SHAHIN_LLVM_PREFIX/bin/clang" --version >/dev/null
echo "LLVM 18 tools resolve"

cargo check --all-targets
echo "cargo check --all-targets passed"

cargo xtask certify --fast
echo "cargo xtask certify --fast passed"
