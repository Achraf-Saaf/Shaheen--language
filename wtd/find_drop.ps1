param([string]$Mir, [string]$Fn = "w_x62ax642x62fx645")
$text = [System.IO.File]::ReadAllText($Mir)
$idx = $text.IndexOf("`"$Fn`"")
if ($idx -lt 0) { "fn not found"; exit }
$from = [Math]::Max(0, $idx - 2000)
$len = [Math]::Min(9000, $text.Length - $from)
$text.Substring($from, $len)
