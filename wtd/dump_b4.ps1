param([string[]]$Files, [string]$Out = "A:\wtd\wtd\.tmp\dump.mir")
$env:TEMP = "A:\wtd\wtd\.tmp"
$env:TMP = "A:\wtd\wtd\.tmp"
$merged = ""
foreach ($f in $Files) {
    $env:SHAHIN_DUMP_MIR_BEFORE = $Out + "." + [System.IO.Path]::GetFileNameWithoutExtension($f)
    & .\target\debug\shahin.exe --dump-gate-report $f 2>&1 | Out-Null
    Remove-Item Env:SHAHIN_DUMP_MIR_BEFORE
}
