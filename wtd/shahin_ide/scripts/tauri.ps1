param(
    [ValidateSet("dev", "build")]
    [string]$Mode = "dev"
)

$ErrorActionPreference = "Stop"

$ideRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent $ideRoot
$tempDir = Join-Path $ideRoot ".build-temp"
New-Item -ItemType Directory -Force -Path $tempDir | Out-Null

# Locate the installed Visual Studio C++ toolchain. Prefer vswhere, but retain
# the standard Build Tools path as a deterministic fallback.
$programFilesX86 = [Environment]::GetFolderPath("ProgramFilesX86")
$vswhere = Join-Path $programFilesX86 "Microsoft Visual Studio\Installer\vswhere.exe"
$vsInstall = $null
if (Test-Path -LiteralPath $vswhere) {
    $vsInstall = (& $vswhere -latest -products "*" -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
}
if (-not $vsInstall) {
    $candidate = Join-Path $programFilesX86 "Microsoft Visual Studio\2022\BuildTools"
    if (Test-Path -LiteralPath (Join-Path $candidate "Common7\Tools\VsDevCmd.bat")) {
        $vsInstall = $candidate
    }
}
if (-not $vsInstall) {
    throw "Visual Studio Build Tools with the x64 C++ workload were not found. Install Microsoft.VisualStudio.Workload.VCTools and the Windows 11 SDK."
}

$vsDevCmd = Join-Path $vsInstall "Common7\Tools\VsDevCmd.bat"
if (-not (Test-Path -LiteralPath $vsDevCmd)) {
    throw "VsDevCmd.bat was not found: $vsDevCmd"
}

# Import the full MSVC + Windows SDK environment into this PowerShell process.
# This supplies INCLUDE, LIB, PATH, VCToolsInstallDir and WindowsSdkDir.
$commandLine = 'call "' + $vsDevCmd + '" -no_logo -arch=x64 -host_arch=x64 >nul && set'
$environmentLines = & $env:ComSpec /d /c $commandLine
if ($LASTEXITCODE -ne 0) {
    throw "VsDevCmd failed with exit code $LASTEXITCODE"
}
foreach ($line in $environmentLines) {
    $separator = $line.IndexOf("=")
    if ($separator -gt 0 -and -not $line.StartsWith("=")) {
        $name = $line.Substring(0, $separator)
        $value = $line.Substring($separator + 1)
        Set-Item -Path "Env:$name" -Value $value
    }
}

$msvcLinker = Join-Path $env:VCToolsInstallDir "bin\Hostx64\x64\link.exe"
$compiler = Join-Path $env:VCToolsInstallDir "bin\Hostx64\x64\cl.exe"
if (-not (Test-Path -LiteralPath $msvcLinker) -or -not (Test-Path -LiteralPath $compiler)) {
    throw "MSVC x64 linker/compiler are missing under $env:VCToolsInstallDir"
}

# Use the installed MSVC linker for Rust. The repository's lld-link is
# denied when creating executable outputs by the current Windows security
# policy; MSVC link.exe was verified with this toolchain.
$linker = $msvcLinker
if (-not (Test-Path -LiteralPath (Join-Path $env:WindowsSdkDir "Lib\$($env:WindowsSDKVersion)um\x64"))) {
    throw "Windows SDK x64 import libraries were not found under $env:WindowsSdkDir"
}

$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
$env:CARGO_BUILD_TARGET = "x86_64-pc-windows-msvc"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $linker
$env:CARGO_PROFILE_DEV_DEBUG = "0"
$env:SHAHIN_COMPILER_DIR = $repoRoot
$env:TEMP = $tempDir
$env:TMP = $tempDir

# Shahin's compiler has its own isolated linker stubs. Do not leak those flags
# into the Tauri application build, which uses the real MSVC CRT and Windows SDK.
Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS -ErrorAction SilentlyContinue
Remove-Item Env:RUSTDOCFLAGS -ErrorAction SilentlyContinue

Write-Host "Visual Studio: $vsInstall"
Write-Host "MSVC C compiler: $compiler"
Write-Host "Rust linker: $linker"
Write-Host "Windows SDK: $env:WindowsSdkDir ($env:WindowsSDKVersion)"
Write-Host "Rust target: $env:CARGO_BUILD_TARGET"
Write-Host "Build mode: $Mode"

# P4/S8 (M6): Tauri's build script requires the externalBin resource to exist
# even in dev. Stage the sidecar matching this mode — debug for `dev`
# (resolve_sidecar prefers target/debug anyway), release for `build` so the
# installer never ships a debug binary.
$sidecarProfile = if ($Mode -eq "build") { "release" } else { "debug" }
& (Join-Path $PSScriptRoot "bundle-sidecar.ps1") -Profile $sidecarProfile
if ($LASTEXITCODE -ne 0) { throw "bundle-sidecar.ps1 failed with exit code $LASTEXITCODE" }

Push-Location $ideRoot
try {
    & npm.cmd run tauri -- $Mode --target x86_64-pc-windows-msvc
    $code = $LASTEXITCODE
    if ($code -ne 0) {
        throw "Tauri $Mode failed with exit code $code"
    }
}
finally {
    Pop-Location
}
