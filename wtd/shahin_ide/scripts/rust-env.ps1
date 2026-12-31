param(
    # Runs the #[ignore]d live tests: they call the real compiler, so they need
    # a built shahin binary and up to a few minutes. `--` cannot cross a
    # `-File` command line (PowerShell stops binding parameters there and then
    # refuses the positional "test"), so the separator is added here instead.
    [switch]$Live,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$CargoArgs = @("check", "--message-format", "short")
)

# Runs a cargo command for src-tauri with the same MSVC environment that
# scripts/tauri.ps1 uses. The Rust backend links against WebView2 and needs
# link.exe from the Visual Studio C++ workload; a bare `cargo test` in a plain
# shell fails with "linker `lld-link.exe` not found" (the repository's lld is
# blocked by local security policy from writing executables).
#
# This touches only the IDE's own target directory. It never builds the
# compiler, which is `build_compiler` inside the app and locks the compiler's
# target directory while another workstream may be using it.

$ErrorActionPreference = "Stop"

$ideRoot = Split-Path -Parent $PSScriptRoot
$srcTauri = Join-Path $ideRoot "src-tauri"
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
if (-not (Test-Path -LiteralPath $vsDevCmd)) {
    throw "VsDevCmd.bat was not found: $vsDevCmd"
}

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

Push-Location $srcTauri
try {
    $forwarded = @($CargoArgs)
    if ($Live) {
        if (-not ($forwarded -contains "test")) {
            # ASCII only on purpose: powershell.exe reads a BOM-less script as
            # ANSI, so Arabic written here would arrive garbled to the operator.
            throw "-Live passes the ignored tests to the test runner and needs the `test` command."
        }
        $forwarded += @("--", "--ignored", "--test-threads=1", "--nocapture")
    }
    & cargo @forwarded
    $code = $LASTEXITCODE
}
finally {
    Pop-Location
}
exit $code
