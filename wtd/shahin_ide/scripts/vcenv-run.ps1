param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Cmd = @()
)

# Runs an arbitrary command with the same MSVC environment that
# rust-env.ps1 establishes for src-tauri (VsDevCmd + MSVC linker +
# RUSTUP_TOOLCHAIN). Needed for the source-mutation gate, which invokes
# plain `cargo` and therefore inherits this environment.

$ErrorActionPreference = "Stop"

$ideRoot = Split-Path -Parent $PSScriptRoot
$tempDir = Join-Path $ideRoot ".build-temp"
New-Item -ItemType Directory -Force -Path $tempDir | Out-Null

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
    throw "Visual Studio Build Tools with the x64 C++ workload were not found."
}

$vsDevCmd = Join-Path $vsInstall "Common7\Tools\VsDevCmd.bat"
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

$linker = Join-Path $env:VCToolsInstallDir "bin\Hostx64\x64\link.exe"
if (-not (Test-Path -LiteralPath $linker)) {
    throw "MSVC x64 linker is missing under $env:VCToolsInstallDir"
}

$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
$env:CARGO_BUILD_TARGET = "x86_64-pc-windows-msvc"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $linker
$env:CARGO_PROFILE_DEV_DEBUG = "0"
$env:TEMP = $tempDir
$env:TMP = $tempDir
Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS -ErrorAction SilentlyContinue
Remove-Item Env:RUSTDOCFLAGS -ErrorAction SilentlyContinue

if ($Cmd.Count -eq 0) {
    throw "usage: vcenv-run.ps1 <command> [args...]"
}
& $Cmd[0] @($Cmd | Select-Object -Skip 1)
exit $LASTEXITCODE
