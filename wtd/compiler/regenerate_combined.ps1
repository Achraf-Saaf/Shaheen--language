# Regenerate combined_self_host.sha from individual source files

$files = @(
    "compiler/token.sha"
    "compiler/span.sha"
    "compiler/diagnostic.sha"
    "compiler/lexer_state.sha"
    "compiler/token_stream.sha"       # كان مفقوداً — أضيف
    "compiler/lexer.sha"
    "compiler/ast.sha"
    "compiler/parser/precedence.sha"
    "compiler/parser/diagnostics.sha"
    "compiler/parser/type_parser.sha"
    "compiler/parser/pattern.sha"
    "compiler/parser/expression.sha"
    "compiler/parser/statement.sha"
    "compiler/parser/parser.sha"
    "compiler/ast_printer.sha"
    "compiler/ast_validator.sha"
    "compiler/self_host.sha"
)

$projectRoot = Split-Path -Parent $PSScriptRoot
Set-Location $projectRoot
$outputLines = @()
foreach ($f in $files) {
    $lines = Get-Content -LiteralPath $f -Encoding UTF8
    foreach ($line in $lines) {
        # Skip import lines (استورد)
        if ($line -match '^استورد ') {
            continue
        }
        # Skip extern declarations already provided by stdlib, except compiler-specific ones
        # and array/string externs needed for ownership signatures
        if ($line -match '^خارجي دالة ') {
            $keepExterns = @('قيمة_نص_المفردة', 'مصفوفة_جديدة', 'مصفوفة_أضف', 'مصفوفة_احصل', 'مصفوفة_طول', 'طول_نص', 'ربط_نصوص', 'نص_فرعي', 'مقارنة_نصوص', 'حرف_في_موضع', 'حرف_في_موضع_م', 'حرف_إلى_نص', 'حرف_الى_نص', 'عدد_إلى_نص', 'عدد_الى_نص', 'منطقي_إلى_نص', 'منطقي_الى_نص', 'نص_إلى_عدد', 'نص_الى_عدد', 'اطبع_نص', 'اطبع_رقم', 'قيمة_نص_المفردة')
            $shouldKeep = $false
            foreach ($name in $keepExterns) {
                if ($line -match $name) {
                    $shouldKeep = $true
                    break
                }
            }
            if (-not $shouldKeep) {
                continue
            }
        }
        $outputLines += $line
    }
    $outputLines += ""
}
$text = $outputLines -join "`n"
[System.IO.File]::WriteAllText(
    (Join-Path $projectRoot "compiler/combined_self_host.sha"),
    $text,
    [System.Text.UTF8Encoding]::new($false)
)
Write-Output "Regenerated combined_self_host.sha ($($outputLines.Count) lines)"

# ==================== Verification ====================
Write-Output "Verifying structural integrity..."
$content = Get-Content -LiteralPath (Join-Path $projectRoot "compiler/combined_self_host.sha") -Encoding UTF8 -Raw

# A literal replacement marker means Arabic source was lost before parsing.
# Stop here rather than generating a deceptively valid-looking self-host input.
if ($content -match '\?{2,}') {
    Write-Error "Verification FAILED — replacement characters found in self-host source."
    exit 1
}

$checks = @(
    @{Name="هيكل تيار_مفردات"; Pattern="هيكل تيار_مفردات"}
    @{Name="دالة تقدم_التيار (token_stream)"; Pattern="دالة تقدم_التيار\(ت: &متحرك تيار_مفردات\)"}
    @{Name="دالة تطلع (token_stream)"; Pattern="دالة تطلع\(ت: &تيار_مفردات\)"}
    @{Name="دالة هل_انتهى_التيار (token_stream)"; Pattern="دالة هل_انتهى_التيار\(ت: &تيار_مفردات\)"}
    @{Name="هيكل حالة_محلل"; Pattern="هيكل حالة_محلل"}
    @{Name="دالة تقدم_الحالة (lexer_state)"; Pattern="دالة تقدم_الحالة\(س: حالة_محلل\)"}
    @{Name="دالة هل_انتهت_الحالة (lexer_state)"; Pattern="دالة هل_انتهت_الحالة\(س: &حالة_محلل\)"}
    @{Name="هيكل محلل"; Pattern="هيكل محلل"}
    @{Name="دالة حلل_برنامج"; Pattern="دالة حلل_برنامج"}
    @{Name="هيكل عقدة_تعبير"; Pattern="هيكل عقدة_تعبير"}
    @{Name="هيكل عقدة_جملة"; Pattern="هيكل عقدة_جملة"}
    @{Name="هيكل برنامج"; Pattern="هيكل برنامج"}
)

$allPassed = $true
foreach ($check in $checks) {
    if ($content -match $check.Pattern) {
        Write-Output "  ✓ $($check.Name)"
    } else {
        Write-Output "  ✗ $($check.Name) — مفقود!"
        $allPassed = $false
    }
}

if ($allPassed) {
    Write-Output "Verification PASSED."
} else {
    Write-Output "Verification FAILED — المشروع المدمج ناقص عناصر أساسية."
    exit 1
}
