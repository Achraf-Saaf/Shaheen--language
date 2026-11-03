param([string]$Dir = "compiler", [string]$Out = "corpus_sweep.txt")
$ErrorActionPreference = "Continue"
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
$lines = @()
Get-ChildItem -Path $Dir -Filter *.sha | ForEach-Object {
    $out = & .\target\debug\shahin.exe --dump-gate-report $_.FullName 2>&1 | Out-String
    $verdict = if ($out -match "verdict=(\w+)") { $matches[1] } else { "NONE" }
    $failedOb = ([regex]::Matches($out, "status=(Failed|Unavailable)")) | ForEach-Object { $_.Value }
    $conflict = if ($out -match "ARENA BORROW CONFLICT\] (\w+): ([^\r\n]+)") { $matches[1] + ": " + $matches[2] } else { "" }
    $lines += ($_.Name + "`t" + $verdict + "`t" + ($failedOb -join ",") + "`t" + $conflict)
}
[System.IO.File]::WriteAllLines((Join-Path (Get-Location) $Out), $lines)
$lines | ForEach-Object { $_.Replace("`t", " | ") }
