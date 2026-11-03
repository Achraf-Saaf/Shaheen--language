param(
    [string]$Command = "cargo check --message-format short"
)

$ErrorActionPreference = "Stop"

$ideRoot = "A:\wtd\wtd\shahin_ide"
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
    throw "Visual Studio Build Tools not found"
}

$vsDevCmd = Join-Path $vsInstall "Common7\Tools\VsDevCmd.bat"
$commandLine = 'call "' + $vsDevCmd + '" -no_logo -arch=x64 -host_arch=x64 >nul && set'
$environmentLines = & $env:ComSpec /d /c $commandLine
foreach ($line in $environmentLines) {
    $separator = $line.IndexOf("=")
    if ($separator -gt 0 -and -not $line.StartsWith("=")) {
        $name = $line.Substring(0, $separator)
        $value = $line.Substring($separator + 1)
        Set-Item -Path "Env:$name" -Value $value
    }
}

$linker = Join-Path $env:VCToolsInstallDir "bin\Hostx64\x64\link.exe"
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
$env:CARGO_BUILD_TARGET = "x86_64-pc-windows-msvc"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $linker
$env:CARGO_PROFILE_DEV_DEBUG = "0"
$env:TEMP = $tempDir
$env:TMP = $tempDir
Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS -ErrorAction SilentlyContinue
Remove-Item Env:RUSTDOCFLAGS -ErrorAction SilentlyContinue

Push-Location (Join-Path $ideRoot "src-tauri")
try {
    Invoke-Expression $Command
    Write-Host "EXIT=$LASTEXITCODE"
}
finally {
    Pop-Location
}
