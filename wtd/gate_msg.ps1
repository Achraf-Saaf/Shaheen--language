param([string]$File)
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
$out = & .\target\debug\shahin.exe --dump-gate-report $File 2>&1 | Out-String
$out -split "`n" | Where-Object { $_ -match "borrow record|Rvalue::Borrow" } | Select-Object -First 6
