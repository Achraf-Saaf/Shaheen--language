param([string]$File, [string]$Out)
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
$env:SHAHIN_DUMP_MIR_BEFORE = $Out
& .\target\debug\shahin.exe --dump-gate-report $File 2>&1 | Out-Null
