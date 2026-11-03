param([string]$Files)
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
foreach ($f in ($Files -split ",")) {
    "== $f"
    & .\target\debug\shahin.exe --dump-gate-report $f 2>&1 |
        Select-String -Pattern "GATE-REPORT|GATE-DIAG|errorE|GATE-OBL code=OGA-DROP" |
        ForEach-Object { $_.Line }
}
