# Shahin build environment setup — no machine-specific absolute paths in Git.
#
# Usage (run from the workspace root, once per shell):
#   .\setup_env.ps1
#   cargo build --locked
#
# Behavior:
#   1. Reads SHAHIN_LLVM_PREFIX if already set; otherwise auto-detects a
#      clang+llvm-* toolchain under the workspace root.
#   2. Validates the toolchain (bin/lld-link.exe, bin/llc.exe, bin/clang.exe,
#      bin/llvm-lib.exe, bin/llvm-mc.exe, lib/).
#   3. Prepends <root>\bin to $env:PATH for this shell.
#   4. Sets $env:LIB to "<workspace>\dummy_libs;<llvm>\lib" so lld-link (the
#      named linker in .cargo/config.toml) finds kernel32/ntdll/userenv/etc.
#      import libs and the LLVM static/import libraries at link time.
#
# To make the prefix persist for all future shells (machine/user level):
#   .\setup_env.ps1 -Persist
# This writes SHAHIN_LLVM_PREFIX as a user environment variable (no rewrite of
# the machine PATH; PATH still gets <root>\bin for the current shell only).

param(
    [switch]$Persist
)

$ErrorActionPreference = "Stop"

$wsRoot = Split-Path -Parent $MyInvocation.MyCommand.Path

function Test-ToolchainRoot([string]$root) {
    if (-not $root) { return $false }
    $bin = Join-Path $root "bin"
    return ((Test-Path (Join-Path $bin "lld-link.exe")) -and
            (Test-Path (Join-Path $bin "llc.exe")) -and
            (Test-Path (Join-Path $bin "clang.exe")) -and
            (Test-Path (Join-Path $bin "llvm-lib.exe")) -and
            (Test-Path (Join-Path $bin "llvm-mc.exe")) -and
            (Test-Path (Join-Path $root "lib")))
}

# 1. Resolve the prefix.
$prefix = $env:SHAHIN_LLVM_PREFIX
if (-not $prefix -or -not (Test-ToolchainRoot $prefix)) {
    Write-Host "SHAHIN_LLVM_PREFIX not set (or invalid). Searching under $wsRoot ..."
    $candidates = @(Get-ChildItem -LiteralPath $wsRoot -Directory -Filter "clang+llvm-*" -ErrorAction SilentlyContinue |
        ForEach-Object { $_.FullName })
    foreach ($cand in $candidates) {
        if (Test-ToolchainRoot $cand) { $prefix = $cand; break }
        # Handle the nested same-name layout (extract of extract).
        $nested = Join-Path $cand (Split-Path -Leaf $cand)
        if (Test-ToolchainRoot $nested) { $prefix = $nested; break }
    }
    if (-not $prefix) {
        throw "SHAHIN_LLVM_PREFIX is not set and no valid clang+llvm-18.1.0 toolchain was found under $wsRoot. Set the environment variable and re-run."
    }
}

if (-not (Test-ToolchainRoot $prefix)) {
    throw "Invalid LLVM toolchain root '$prefix'. Expected bin/lld-link.exe, bin/llc.exe, bin/clang.exe, bin/llvm-lib.exe, bin/llvm-mc.exe and lib/."
}

# Export the resolved root so build.rs sees it even when it was auto-detected.
$env:SHAHIN_LLVM_PREFIX = $prefix

# 3. Prepend <root>\bin to PATH for this shell.
$bin = Join-Path $prefix "bin"
if ($env:PATH -notlike "*$bin*") {
    $env:PATH = "$bin;$env:PATH"
}

# 3b. Resolve the w64devkit (MinGW GCC) root used by compile_to_exe (SHAHIN_W64DEVKIT).
#     If not set, search under $wsRoot for a w64devkit dir containing bin/gcc.exe.
$w64 = $env:SHAHIN_W64DEVKIT
if ($w64 -and (Test-Path -LiteralPath (Join-Path $w64 "bin\gcc.exe"))) {
    # keep as-is
} else {
    $w64 = Get-ChildItem -LiteralPath $wsRoot -Directory -Filter "w64devkit*" -ErrorAction SilentlyContinue |
        ForEach-Object { $_.FullName } |
        Where-Object { Test-Path -LiteralPath (Join-Path $_ "bin\gcc.exe") } |
        Select-Object -First 1
    if ($w64) {
        $env:SHAHIN_W64DEVKIT = $w64
        Write-Host "SHAHIN_W64DEVKIT (auto-detected) = $w64"
    }
}
if ($w64) {
    $gccBin = Join-Path $w64 "bin"
    if ($env:PATH -notlike "*$gccBin*") {
        $env:PATH = "$gccBin;$env:PATH"
    }
}

# 4. lld-link import-lib search path: workspace dummy_libs + LLVM lib.
$dummyLibs = Join-Path $wsRoot "dummy_libs"
$llvmLib = Join-Path $prefix "lib"
if (Test-Path -LiteralPath $dummyLibs) {
    $env:LIB = "$dummyLibs;$llvmLib"
    Write-Host "LIB = $env:LIB"
} else {
    Write-Host "WARNING: $dummyLibs not found; build.rs should regenerate it before linking."
}

# 5. Pre-generate the link-time stub artifacts so the very first `cargo build`
#    succeeds. Cargo links dependency build-scripts (e.g. zmij) *before* running
#    this project's build.rs, and those links need the dummy import libs to
#    already exist on disk. build.rs also regenerates them (freshness-checked),
#    but it runs too late for the first build of a clean clone.
function Generate-StubArtifacts([string]$Root, [string]$Bin) {
    $crtStub = Join-Path $Root "crt_stub"
    if (Test-Path -LiteralPath (Join-Path $crtStub "tls_stub.s")) {
        $mc = Join-Path $Bin "llvm-mc.exe"
        $jobs = @(
            @{ Src = "tls_stub.s";    Out = "tls_stub.obj" },
            @{ Src = "round_stub.s";  Out = "round_stub.obj" },
            @{ Src = "crt_stub.s";    Out = "crt_stub_stripped.obj" }
        )
        foreach ($j in $jobs) {
            $src = Join-Path $crtStub $j.Src
            $out = Join-Path $crtStub $j.Out
            if ((Test-Path -LiteralPath $src) -and -not (Test-Path -LiteralPath $out)) {
                & $mc "-triple=x86_64-pc-windows-msvc" "-filetype=obj" $src "-o" $out
                if ($LASTEXITCODE -ne 0) { throw "llvm-mc failed for $($j.Src)" }
                Write-Host "generated $out"
            }
        }
    }
    $dummyLibs = Join-Path $Root "dummy_libs"
    if (Test-Path -LiteralPath $dummyLibs) {
        $lib = Join-Path $Bin "llvm-lib.exe"
        Get-ChildItem -LiteralPath $dummyLibs -Filter "*.def" | ForEach-Object {
            $out = $_.FullName -replace '\.def$', '.lib'
            if (-not (Test-Path -LiteralPath $out)) {
                & $lib "/def:$($_.FullName)" "/machine:x64" "/out:$out"
                if ($LASTEXITCODE -ne 0) { throw "llvm-lib failed for $($_.Name)" }
                Write-Host "generated $out"
            }
        }
    }
}

Generate-StubArtifacts $wsRoot $bin

# 6. RUSTFLAGS for every crate (including dependency build-scripts). Cargo links
#    dependencies with lld-link BEFORE this project's build.rs runs, and those
#    links need the CRT/TLS stub objects + /INCLUDE:_tls_used too. build.rs can
#    only emit link-args for the final crate, so we set the global RUSTFLAGS here
#    with paths built from $wsRoot (portable: nothing machine-specific is stored
#    in Git).
$crtStubDir = Join-Path $wsRoot "crt_stub"
$rustflags = @(
    "-C link-arg=/INCLUDE:_tls_used",
    ("-C link-arg=" + (Join-Path $crtStubDir "tls_stub.obj")),
    ("-C link-arg=" + (Join-Path $crtStubDir "round_stub.obj")),
    ("-C link-arg=" + (Join-Path $crtStubDir "crt_stub_stripped.obj"))
) -join " "
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $rustflags
Write-Host "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"

# 7. RUSTDOCFLAGS: rustdoc uses a separate driver that does NOT inherit RUSTFLAGS,
#    so doctest links would miss the CRT/TLS stub objects. Set the same link-args
#    for doctests so `cargo test --locked` is fully green in a clean clone.
$env:RUSTDOCFLAGS = $rustflags
Write-Host "RUSTDOCFLAGS = $env:RUSTDOCFLAGS"

if ($Persist) {
    [System.Environment]::SetEnvironmentVariable("SHAHIN_LLVM_PREFIX", $prefix, "User")
    Write-Host "Persisted SHAHIN_LLVM_PREFIX (User scope) = $prefix"
}

Write-Host "SHAHIN_LLVM_PREFIX = $prefix"
Write-Host "PATH prepended: $bin"
Write-Host "Ready: cargo build --locked"
