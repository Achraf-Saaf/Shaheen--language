param([string]$File)
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
& .\target\debug\shahin.exe --dump-gate-report $File 2>&1 | Select-String -Pattern "GATE-REPORT|GATE-OBL code|ARENA BORROW|status=Failed" | ForEach-Object { $_.Line }
