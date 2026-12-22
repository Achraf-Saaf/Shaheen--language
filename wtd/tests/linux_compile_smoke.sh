#!/usr/bin/env bash
set -euo pipefail

shahin="${1:?usage: linux_compile_smoke.sh <shahin-binary>}"
shahin="$(cd "$(dirname "$shahin")" && pwd)/$(basename "$shahin")"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cd "$tmp"
cat > hello.sha <<'EOF'
دالة الرئيسيه() -> رقم {
    رجع 0
}
EOF

"$shahin" hello.sha >/dev/null
[ -x ./output ] || {
    echo "expected ./output executable was not produced" >&2
    exit 1
}
./output
echo "linux compile smoke: OK"
