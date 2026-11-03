param([string]$Src = "tmp_cli\drop_local6.sha", [string]$Before = "A:\wtd\wtd\.tmp\c1.mir", [string]$After = "A:\wtd\wtd\.tmp\c2.mir")
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
$env:SHAHIN_DUMP_MIR_BEFORE = $Before
& .\target\debug\shahin.exe --dump-gate-report $Src 2>&1 | Select-String -Pattern "GATE-REPORT|GATE-DIAG" | ForEach-Object { $_.Line }
$env:SHAHIN_NO_MIR_OPT = "1"
& .\target\debug\shahin.exe --dump-gate-report $Src 2>&1 | Select-String -Pattern "GATE-REPORT|GATE-DIAG" | ForEach-Object { $_.Line }
Remove-Item Env:SHAHIN_NO_MIR_OPT
Remove-Item Env:SHAHIN_DUMP_MIR_BEFORE
