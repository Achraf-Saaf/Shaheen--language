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

# Repair a shell poisoned by an older version of this script. It exported CRT
# link flags (crt_stub objects, vcruntime.lib/ucrt.lib/msvcrt.lib) into
# RUSTFLAGS-like variables; every link then fails on __vcrt_initialize /
# __acrt_initialize. Only values carrying those old flags are removed.
for _stale in RUSTFLAGS RUSTDOCFLAGS CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS; do
    _val="${!_stale:-}"
    if [ -n "$_val" ] && printf '%s' "$_val" | grep -Eq 'crt_stub|vcruntime\.lib|msvcrt\.lib|ucrt\.lib'; then
        unset "$_stale"
        echo "Cleared stale $_stale (left by an older setup_env.sh)."
    fi
done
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

_tmp_unix="$(_win "$_ws_unix/..")/.shahin_tmp"
mkdir -p "$_tmp_unix"
export TEMP="$_tmp_unix" TMP="$_tmp_unix" TMPDIR="$_tmp_unix"

# --- Native MSVC/UCRT runtime libraries (mirror of setup_env.ps1 sections
# 2b/4/6). setup_env.sh used to hand the linker only dummy_libs + the LLVM
# import libs, which is enough for Shahin's own binaries but NOT for Rust
# dependency build scripts (they link before build.rs ever runs and need the
# real CRT: memcpy/strlen/exit/__CxxFrameHandler3). On a warm target/ that gap
# was invisible; after target/ was cleared every `cargo build` died with
# "lld-link: error: undefined symbol: exit". Order matters: the real runtime
# libraries come first, Shahin's minimal Win32 stubs after them.
_unixp() {
    if command -v cygpath >/dev/null 2>&1; then cygpath -u "$1"; else printf '/c%s' "${1#C:}"; fi
}
# 8.3 form of a Windows directory, so "Program Files (x86)" cannot split a
# whitespace-separated -C link-arg=/LIBPATH:... value.
_shortp() {
    local s
    s=$(powershell -NoProfile -Command "\$f=New-Object -ComObject Scripting.FileSystemObject; \$f.GetFolder('$1').ShortPath" 2>/dev/null | tr -d '\r\n')
    case "$s" in
        *' '*|'') printf '%s' "$1" ;;
        *)        printf '%s' "$s" ;;
    esac
}

_pf86="${PROGRAMFILES_X86:-}"
[ -n "$_pf86" ] && _pf86="$(_unixp "$_pf86")"
[ -n "$_pf86" ] && [ -d "$_pf86" ] || _pf86="/c/Program Files (x86)"

_msvc_lib_unix=""
_msvc_bin_unix=""
_sdk_ucrt_unix=""
_sdk_um_unix=""
_vswhere="$_pf86/Microsoft Visual Studio/Installer/vswhere.exe"
if [ -x "$_vswhere" ]; then
    _vs_win=$("$_vswhere" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>/dev/null | tr -d '\r' | tail -1)
    if [ -n "$_vs_win" ]; then
        _vs_unix="$(_unixp "$_vs_win")"
        _msvc_root=$(ls -d "$_vs_unix"/VC/Tools/MSVC/*/ 2>/dev/null | sort -V | tail -1)
        if [ -n "$_msvc_root" ] && [ -d "${_msvc_root}lib/x64" ]; then
            _msvc_lib_unix="${_msvc_root%/}/lib/x64"
            _msvc_bin_unix="${_msvc_root%/}/bin/Hostx64/x64"
        fi
    fi
fi
_sdk_ver=$(ls -d "$_pf86"/Windows\ Kits/10/Lib/*/ 2>/dev/null | sort -V | tail -1)
if [ -n "$_sdk_ver" ] && [ -d "${_sdk_ver}ucrt/x64" ] && [ -d "${_sdk_ver}um/x64" ]; then
    _sdk_ucrt_unix="${_sdk_ver%/}/ucrt/x64"
    _sdk_um_unix="${_sdk_ver%/}/um/x64"
fi
[ -d "$_msvc_bin_unix" ] && export PATH="$_msvc_bin_unix:$_ws_unix:$PATH"

_dummy_unix="$_ws_unix/dummy_libs"
_lib_entries=""
for _lib in "$_msvc_lib_unix" "$_sdk_ucrt_unix" "$_sdk_um_unix" "$_dummy_unix" "$(_unixp "$SHAHIN_LLVM_PREFIX")/lib"; do
    [ -d "$_lib" ] || continue
    _lib_entries="${_lib_entries:+$_lib_entries;}$(_win "$_lib")"
done
if [ -n "$_lib_entries" ]; then export LIB="$_lib_entries"; fi

_crt="$(_win "$_ws_unix")/crt_stub"

# Cargo links dependency build scripts before this project's build.rs runs, so
# the stub artifacts have to exist on disk already; build.rs regenerates them,
# but too late for the first build of a cleared target/.
if [ ! -f "$_crt/tls_stub.obj" ] || [ ! -f "$_crt/round_stub.obj" ] || [ ! -f "$_crt/crt_stub_stripped.obj" ]; then
    _mc="$(_unixp "$SHAHIN_LLVM_PREFIX")/bin/llvm-mc.exe"
    if [ -x "$_mc" ]; then
        for _pair in "tls_stub.s:tls_stub.obj" "round_stub.s:round_stub.obj" "crt_stub.s:crt_stub_stripped.obj"; do
            _src="$_crt/${_pair%%:*}" _out="$_crt/${_pair##*:}"
            [ -f "$_src" ] && [ ! -f "$_out" ] && MSYS_NO_PATHCONV=1 "$_mc" -triple=x86_64-pc-windows-msvc -filetype=obj "$_src" -o "$_out"
        done
    fi
fi
if [ -d "$_dummy_unix" ] && ! ls "$_dummy_unix"/*.lib >/dev/null 2>&1; then
    _llvm_lib="$(_unixp "$SHAHIN_LLVM_PREFIX")/bin/llvm-lib.exe"
    if [ -x "$_llvm_lib" ]; then
        for _def in "$_dummy_unix"/*.def; do
            [ -f "$_def" ] || continue
            # Git Bash rewrites a "/def:D:/..." argument into a Windows path
            # list ("C:/Program Files/Git/def;D:\..."), and llvm-lib.exe is a
            # native program that cannot open a "/d/..." path. Pass Windows
            # paths and turn argument conversion off for this call only.
            _def_win="$(cd "$(dirname "$_def")" && pwd -W)/$(basename "$_def")"
            MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' "$_llvm_lib" "/def:$_def_win" /machine:x64 "/out:${_def_win%.def}.lib"
        done
    fi
fi

# 6. Link flags: none are set here.
#    build.rs puts the MSVC/UCRT library directories on the linker search
#    path (it discovers them with vswhere and the newest Windows SDK), and
#    .cargo/config.toml selects lld-link.exe. Extra RUSTFLAGS link-args only
#    forced a full rebuild and duplicated CRT imports, which broke links with
#    "__vcrt_initialize"/"__acrt_initialize" (static vs import libs).
#    The LIB environment variable (set above) supplies the search paths to
#    lld-link for dependency build scripts.
if [ -z "$_msvc_lib_unix" ] || [ -z "$_sdk_ucrt_unix" ] || [ -z "$_sdk_um_unix" ]; then
    echo "setup_env: WARNING: no Visual Studio C++ runtime / Windows SDK libraries found; MSVC-target links may fail on CRT symbols." >&2
fi

echo "SHAHIN_LLVM_PREFIX = $SHAHIN_LLVM_PREFIX"
echo "SHAHIN_W64DEVKIT   = ${SHAHIN_W64DEVKIT:-<none>}"
echo "MSVC runtime lib   = ${_msvc_lib_unix:-<none>}"
echo "Windows SDK UCRT   = ${_sdk_ucrt_unix:-<none>}"
echo "Windows SDK UM     = ${_sdk_um_unix:-<none>}"
echo "LIB                = $LIB"
echo "TEMP/TMP           = $TEMP"
echo "Ready: cargo build"
