param([string]$File = "compiler\combined.sha")
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
$env:SHAHIN_DROP_DBG = "1"
Remove-Item .\drop_dbg_before.txt -ErrorAction SilentlyContinue
$out = & .\target\debug\shahin.exe --dump-gate-report $File 2>&1 | Out-String
($out -split "`n" | Where-Object { $_ -match "GATE-OBL code=OGA-DROP |GATE-DIAG|GATE-REPORT" } | Select-Object -First 4) -join "`n"
if (Test-Path .\drop_dbg_before.txt) { "--- after program 1 ---"; Get-Content .\drop_dbg_before.txt -Raw }
