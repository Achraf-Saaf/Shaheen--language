param(
    [Parameter(Mandatory=$true)][string]$OutputBase
)

$ErrorActionPreference = 'Stop'
$root = 'A:\wtd\wtd'
Set-Location $root
$skip = @('.git', '.temp', 'target', '.kilo', 'node_modules', '.cache', '.pytest_cache', '.turbo', 'dist', 'coverage', 'out', '.venv', 'venv', '__pycache__')
$roots = @('src', 'tests', 'examples', 'spec', 'Lang', 'certs', 'crt_stub', 'dummy_libs', 'link_wrapper', 'tools', '.cargo')
$rootFiles = @('Cargo.toml', 'Cargo.lock', 'build.rs', 'setup_env.ps1', 'setup_env.sh')
$stack = New-Object 'System.Collections.Generic.Stack[string]'
foreach ($relRoot in $roots) {
    $fullRoot = Join-Path $root $relRoot
    if (Test-Path -LiteralPath $fullRoot -PathType Container) { $stack.Push($fullRoot) }
}
$files = New-Object System.Collections.Generic.List[string]
foreach ($relFile in $rootFiles) {
    $fullFile = Join-Path $root $relFile
    if (Test-Path -LiteralPath $fullFile -PathType Leaf) { $files.Add($fullFile) }
}

while ($stack.Count -gt 0) {
    $dir = $stack.Pop()
    foreach ($entry in [System.IO.Directory]::EnumerateFileSystemEntries($dir)) {
        $name = [System.IO.Path]::GetFileName($entry)
        $attrs = [System.IO.File]::GetAttributes($entry)
        if (($attrs -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
        if (($attrs -band [System.IO.FileAttributes]::Directory) -ne 0) {
            if ($skip -notcontains $name) { $stack.Push($entry) }
        } else {
            $files.Add($entry)
        }
    }
}

$rows = New-Object System.Collections.Generic.List[object]
foreach ($full in $files) {
    $rel = $full.Substring($root.Length + 1)
    $item = Get-Item -LiteralPath $full
    $hash = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash
    $rows.Add([pscustomobject]@{ Path=$rel; Length=$item.Length; SHA256=$hash })
}
$rows = @($rows | Sort-Object Path)
$csv = $OutputBase + '.csv'
$meta = $OutputBase + '.meta'
$rows | Export-Csv -LiteralPath $csv -NoTypeInformation -Encoding UTF8

$head = (git rev-parse HEAD).Trim()
$branch = (git branch --show-current).Trim()
$status = @(git status --porcelain=v1)
@(
    "HEAD=$head"
    "BRANCH=$branch"
    "STATUS_COUNT=$($status.Count)"
    "MANIFEST_FILES=$($rows.Count)"
    "CAPTURED_UTC=$([DateTime]::UtcNow.ToString('o'))"
) | Set-Content -LiteralPath $meta -Encoding UTF8

Write-Output "MANIFEST=$csv"
Write-Output "META=$meta"
Write-Output "FILES=$($rows.Count)"
Write-Output "HEAD=$head"
Write-Output "BRANCH=$branch"
Write-Output "STATUS_COUNT=$($status.Count)"
