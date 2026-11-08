# Shahin build environment setup — no machine-specific absolute paths in Git.
#
# Usage (run from the workspace root, once per shell):
#   Set-ExecutionPolicy -Scope Process Bypass
#   .\setup_env.ps1
#   cargo build --locked
#
# Behavior:
#   1. Auto-detects the nested clang+llvm-* toolchain under the workspace root.
#   2. Discovers Visual Studio MSVC and Windows SDK x64 runtime libraries.
#   3. Exposes lld-link.exe and link.exe on PATH; .cargo/config.toml continues
#      to select lld-link.exe as Shahin's MSVC linker.
#   4. Supplies real vcruntime/ucrt libraries before Shahin's minimal Win32
#      import stubs, including for dependency build-script links.
#
# To persist linker discovery for future shells:
#   .\setup_env.ps1 -Persist
# This writes SHAHIN_LLVM_PREFIX and only the LLVM/MSVC linker directories to
# the User PATH. It never rewrites the machine PATH. Full per-shell build flags
# are still prepared by running this script in each build shell.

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

# 2b. Discover the native MSVC linker/runtime that accompanies the installed
#     Rust MSVC target. lld-link remains the configured linker; link.exe is
#     exposed as a diagnostic/fallback tool, not selected over lld-link.
$programFilesX86 = [Environment]::GetFolderPath("ProgramFilesX86")
$vswhere = Join-Path $programFilesX86 "Microsoft Visual Studio\Installer\vswhere.exe"
$vsInstall = $null
if (Test-Path -LiteralPath $vswhere) {
    $vsInstall = & $vswhere -latest -products "*" -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null |
        Select-Object -First 1
}
$msvcRoot = $null
$msvcBin = $null
$msvcLib = $null
if ($vsInstall) {
    $msvcVersion = Get-ChildItem -LiteralPath (Join-Path $vsInstall "VC\Tools\MSVC") -Directory -ErrorAction SilentlyContinue |
        Sort-Object { try { [version]$_.Name } catch { [version]"0.0" } } -Descending |
        Select-Object -First 1
    if ($msvcVersion) {
        $msvcRoot = $msvcVersion.FullName
        $msvcBin = Join-Path $msvcRoot "bin\Hostx64\x64"
        $msvcLib = Join-Path $msvcRoot "lib\x64"
    }
}

# Select the newest installed Windows SDK x64 import-library directories.
$sdkUcrt = $null
$sdkUm = $null
$sdkLibRoot = Join-Path $programFilesX86 "Windows Kits\10\Lib"
$sdkVersions = Get-ChildItem -LiteralPath $sdkLibRoot -Directory -ErrorAction SilentlyContinue |
    Sort-Object { try { [version]$_.Name } catch { [version]"0.0" } } -Descending
foreach ($sdkVersion in $sdkVersions) {
    $candidateUcrt = Join-Path $sdkVersion.FullName "ucrt\x64"
    $candidateUm = Join-Path $sdkVersion.FullName "um\x64"
    if ((Test-Path -LiteralPath $candidateUcrt) -and (Test-Path -LiteralPath $candidateUm)) {
        $sdkUcrt = $candidateUcrt
        $sdkUm = $candidateUm
        break
    }
}

# Rustflags are parsed as whitespace-separated arguments. Convert VS/SDK paths
# to their Windows 8.3 form so spaces in "Program Files" cannot split /LIBPATH.
if (-not ("ShahinNativePath" -as [type])) {
    Add-Type -TypeDefinition @"
using System.Text;
using System.Runtime.InteropServices;
public static class ShahinNativePath {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern uint GetShortPathName(string longPath, StringBuilder shortPath, uint bufferLength);
}
"@
}
function ConvertTo-ShahinShortPath([string]$Path) {
    if (-not $Path) { return $Path }
    $buffer = New-Object System.Text.StringBuilder 4096
    $length = [ShahinNativePath]::GetShortPathName($Path, $buffer, [uint32]$buffer.Capacity)
    if ($length -eq 0 -or $length -ge $buffer.Capacity) { return $Path }
    return $buffer.ToString()
}

# 3. Prepend the discovered linker directories to PATH for this shell.
$bin = Join-Path $prefix "bin"
$pathAdditions = @($bin)
if ($msvcBin -and (Test-Path -LiteralPath $msvcBin)) {
    $pathAdditions += $msvcBin
}
foreach ($pathEntry in $pathAdditions) {
    $alreadyPresent = @($env:PATH -split ";" | Where-Object {
        $_.TrimEnd("\") -ieq $pathEntry.TrimEnd("\")
    }).Count -gt 0
    if (-not $alreadyPresent) {
        $env:PATH = "$pathEntry;$env:PATH"
    }
}
Write-Host "MSVC linker bin = $msvcBin"
Write-Host "MSVC runtime lib = $msvcLib"
Write-Host "Windows SDK UCRT = $sdkUcrt"
Write-Host "Windows SDK UM = $sdkUm"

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

# 4. Native MSVC/UCRT libraries must precede Shahin's minimal import stubs.
#    The stubs cover selected Win32 imports; they are not a replacement for the
#    compiler runtime (vcruntime/ucrt) needed by Rust build scripts and tests.
$dummyLibs = Join-Path $wsRoot "dummy_libs"
$llvmLib = Join-Path $prefix "lib"
$libEntries = @()
if ($msvcLib -and (Test-Path -LiteralPath $msvcLib)) { $libEntries += $msvcLib }
if ($sdkUcrt -and (Test-Path -LiteralPath $sdkUcrt)) { $libEntries += $sdkUcrt }
if ($sdkUm -and (Test-Path -LiteralPath $sdkUm)) { $libEntries += $sdkUm }
if (Test-Path -LiteralPath $dummyLibs) { $libEntries += $dummyLibs }
if (Test-Path -LiteralPath $llvmLib) { $libEntries += $llvmLib }
if ($libEntries.Count -gt 0) {
    $env:LIB = $libEntries -join ";"
    Write-Host "LIB = $env:LIB"
} else {
    Write-Host "WARNING: no linker library directories were discovered."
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
#    dependencies with lld-link BEFORE this project's build.rs runs. Inject the
#    TLS stubs and the real MSVC/UCRT runtime libraries into every such link.
$crtStubDir = Join-Path $wsRoot "crt_stub"
$runtimeLinkArgs = @()
if ($msvcLib -and $sdkUcrt -and $sdkUm) {
    $msvcLibShort = ConvertTo-ShahinShortPath $msvcLib
    $sdkUcrtShort = ConvertTo-ShahinShortPath $sdkUcrt
    $sdkUmShort = ConvertTo-ShahinShortPath $sdkUm
    if (($msvcLibShort + $sdkUcrtShort + $sdkUmShort) -match "\s") {
        throw "MSVC/Windows SDK library paths contain spaces and have no usable 8.3 short paths. Cannot safely encode linker /LIBPATH arguments."
    }
    $runtimeLinkArgs = @(
        "-C link-arg=/LIBPATH:$msvcLibShort",
        "-C link-arg=/LIBPATH:$sdkUcrtShort",
        "-C link-arg=/LIBPATH:$sdkUmShort",
        "-C link-arg=vcruntime.lib",
        "-C link-arg=ucrt.lib",
        "-C link-arg=msvcrt.lib"
    )
    Write-Host "MSVC/UCRT runtime link arguments enabled."
} else {
    Write-Warning "Visual Studio C++ runtime or Windows SDK libraries were not found; MSVC-target links may fail on CRT symbols."
}
$rustflags = @(
    "-C link-arg=/INCLUDE:_tls_used",
    ("-C link-arg=" + (Join-Path $crtStubDir "tls_stub.obj")),
    ("-C link-arg=" + (Join-Path $crtStubDir "round_stub.obj")),
    ("-C link-arg=" + (Join-Path $crtStubDir "crt_stub_stripped.obj"))
) + $runtimeLinkArgs
$rustflags = $rustflags -join " "
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $rustflags
Write-Host "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"

# 7. RUSTDOCFLAGS: rustdoc uses a separate driver that does NOT inherit RUSTFLAGS,
#    so doctest links would miss the CRT/TLS stub objects. Set the same link-args
#    for doctests so `cargo test --locked` is fully green in a clean clone.
$env:RUSTDOCFLAGS = $rustflags
Write-Host "RUSTDOCFLAGS = $env:RUSTDOCFLAGS"

if ($Persist) {
    [System.Environment]::SetEnvironmentVariable("SHAHIN_LLVM_PREFIX", $prefix, "User")

    # Persist only the two linker directories at User scope; never rewrite the
    # machine PATH and never duplicate existing entries.
    $userPath = [System.Environment]::GetEnvironmentVariable("Path", "User")
    $userPathEntries = @()
    if ($userPath) {
        $userPathEntries = @($userPath -split ";" | Where-Object { $_ })
    }
    foreach ($pathEntry in $pathAdditions) {
        $exists = @($userPathEntries | Where-Object {
            $_.TrimEnd("\") -ieq $pathEntry.TrimEnd("\")
        }).Count -gt 0
        if (-not $exists) {
            $userPathEntries = @($pathEntry) + $userPathEntries
        }
    }
    [System.Environment]::SetEnvironmentVariable("Path", ($userPathEntries -join ";"), "User")

    Write-Host "Persisted SHAHIN_LLVM_PREFIX (User scope) = $prefix"
    Write-Host "Persisted linker PATH entries (User scope) = $($pathAdditions -join ';')"
}

Write-Host "SHAHIN_LLVM_PREFIX = $prefix"
Write-Host "Linker PATH entries for this shell = $($pathAdditions -join ';')"
Write-Host "Ready: cargo build --locked"
