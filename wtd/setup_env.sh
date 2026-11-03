# Shahin build environment setup for Git Bash / MSYS shells.
#
# Usage (run from the workspace root, once per shell):
#   source ./setup_env.sh
#   cargo build
#
# Mirrors setup_env.ps1. PATH entries must be Unix-style ("/a/wtd/..."): a
# Windows-style entry such as "A:/wtd/..." is split at the drive-letter colon,
# so lld-link.exe is never found and every link fails. The variables consumed
# by build.rs, lld-link and the compiler (SHAHIN_LLVM_PREFIX, LIB, TEMP, the
# link-arg paths) stay Windows-style.

_ws_unix="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)"
_win() { (cd "$1" && pwd -W); }
_unix() { printf '/a/%s' "${1#*:}"; }

_llvm_unix=""
if [ -x "${SHAHIN_LLVM_PREFIX:-}/bin/lld-link.exe" ]; then
    _llvm_unix="$(cd "$SHAHIN_LLVM_PREFIX" && pwd)"
else
    for _outer in "$_ws_unix"/clang+llvm-*/; do
        if [ -x "${_outer}bin/lld-link.exe" ]; then _llvm_unix="${_outer%/}"; break; fi
        _inner="${_outer}$(basename "${_outer%/}")"
        if [ -x "$_inner/bin/lld-link.exe" ]; then _llvm_unix="$_inner"; break; fi
    done
fi
if [ -z "$_llvm_unix" ]; then
    echo "setup_env: no clang+llvm toolchain with bin/lld-link.exe found under $_ws_unix" >&2
    return 1 2>/dev/null || exit 1
fi
export SHAHIN_LLVM_PREFIX="$(_win "$_llvm_unix")"

_w64_unix=""
for _cand in "$_ws_unix"/w64devkit*/; do
    if [ -x "${_cand}bin/gcc.exe" ]; then _w64_unix="${_cand%/}"; break; fi
done
[ -n "$_w64_unix" ] && export SHAHIN_W64DEVKIT="$(_win "$_w64_unix")"

export PATH="$_llvm_unix/bin${_w64_unix:+:$_w64_unix/bin}:$_ws_unix:$PATH"
export LIB="$(_win "$_ws_unix")/dummy_libs;$SHAHIN_LLVM_PREFIX/lib"

_tmp_unix="$(_win "$_ws_unix/..")/.shahin_tmp"
mkdir -p "$_tmp_unix"
export TEMP="$_tmp_unix" TMP="$_tmp_unix" TMPDIR="$_tmp_unix"

_crt="$(_win "$_ws_unix")/crt_stub"
_link_args="-C link-arg=/INCLUDE:_tls_used -C link-arg=$_crt/tls_stub.obj -C link-arg=$_crt/round_stub.obj -C link-arg=$_crt/crt_stub_stripped.obj"
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="$_link_args"
export RUSTDOCFLAGS="$_link_args"

echo "SHAHIN_LLVM_PREFIX = $SHAHIN_LLVM_PREFIX"
echo "SHAHIN_W64DEVKIT   = ${SHAHIN_W64DEVKIT:-<none>}"
echo "LIB                = $LIB"
echo "TEMP/TMP           = $TEMP"
echo "Ready: cargo build"
