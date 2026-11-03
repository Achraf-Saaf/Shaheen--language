param([string]$Mir = "A:\wtd\wtd\.tmp\c1.mir")
$text = [System.IO.File]::ReadAllText($Mir)
$idx = $text.IndexOf([char]34 + "w_drop_local6" + [char]34)
if ($idx -lt 0) { "not found"; exit }
$from = [Math]::Max(0, $idx - 400)
$len = [Math]::Min(14000, $text.Length - $from)
$text.Substring($from, $len)
