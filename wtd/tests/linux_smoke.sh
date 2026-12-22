#!/usr/bin/env bash
set -euo pipefail

: "${SHAHIN_LLVM_PREFIX:?SHAHIN_LLVM_PREFIX must be set}"

[ -x "$SHAHIN_LLVM_PREFIX/bin/llc" ] || {
    echo "missing LLVM tool: $SHAHIN_LLVM_PREFIX/bin/llc" >&2
    exit 1
}
"$SHAHIN_LLVM_PREFIX/bin/llc" --version >/dev/null
echo "LLVM 18 llc resolves"

project_dir="$(cd "$(dirname "$0")/.." && pwd)"
shahin="$project_dir/target/debug/shahin"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cd "$tmp"
cat > hello.sha <<'EOF'
دالة الرئيسيه() -> رقم {
    رجع 0
}
EOF

[ -x "$shahin" ] || {
    echo "missing debug binary: $shahin" >&2
    exit 1
}
"$shahin" hello.sha >/dev/null
[ -x ./output ] || {
    echo "expected ./output executable was not produced" >&2
    exit 1
}
./output
echo "linux compile smoke: OK"

cd "$project_dir"
cargo check --all-targets
echo "cargo check --all-targets passed"

cargo xtask certify --fast
echo "cargo xtask certify --fast passed"
