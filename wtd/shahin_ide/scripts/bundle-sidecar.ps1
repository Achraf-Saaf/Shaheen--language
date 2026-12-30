# P4/S8 (M6): stage the shahin-lsp sidecar for Tauri bundling.
# Tauri v2 externalBin expects src-tauri/binaries/<name>-<target-triple>.exe.
#
#   -Profile release (default): copies target/release/shahin-lsp.exe —
#     required before `tauri:build` so the installer ships the release pair.
#   -Profile debug: copies target/debug/shahin-lsp.exe — only to satisfy the
#     build-script resource check in dev/test; never ship a debug sidecar.
#
# Refuses to run when the requested binary is missing — never stages a
# stale or absent artifact silently.
param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "release",
    [string]$Triple = "x86_64-pc-windows-msvc"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$src = Join-Path $root "..\target\$Profile\shahin-lsp.exe"
$dstDir = Join-Path $PSScriptRoot "..\src-tauri\binaries"
$dst = Join-Path $dstDir "shahin-lsp-$Triple.exe"

if (-not (Test-Path -LiteralPath $src)) {
    throw "sidecar missing: $src — run 'cargo build --$Profile --bin shahin-lsp' first"
}
New-Item -ItemType Directory -Force -Path $dstDir | Out-Null
Copy-Item -LiteralPath $src -Destination $dst -Force
Write-Host "staged $Profile sidecar -> $dst"
