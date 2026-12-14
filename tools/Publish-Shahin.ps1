[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string]$Message
)

$ErrorActionPreference = 'Stop'
# Cargo and Git warnings on stderr must not abort successful native commands.
$PSNativeCommandUseErrorActionPreference = $false

function Invoke-Git {
    param([string[]]$GitArgs)
    & git @GitArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Git command failed: git $($GitArgs -join ' ')"
    }
}

$root = Split-Path -Parent $PSScriptRoot
if (!(Test-Path -LiteralPath (Join-Path $root '.git'))) {
    throw 'The script is not located inside a Shahin Git repository.'
}
$resolvedRoot = (& git -C $root rev-parse --show-toplevel 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($resolvedRoot)) {
    throw 'Could not resolve the Shahin repository root.'
}
$root = $resolvedRoot.Trim()
Set-Location -LiteralPath $root

$branch = (& git branch --show-current).Trim()
if ($LASTEXITCODE -ne 0 -or $branch -ne 'development') {
    throw "Publishing is restricted to the development branch. Current branch: $branch"
}

$origin = (& git remote get-url origin).Trim()
if ($LASTEXITCODE -ne 0 -or $origin -notmatch '(?i)github\.com[:/]Achraf-Saaf/(shahin-language|Shaheen--language)(\.git)?$') {
    throw "Unexpected origin remote. Refusing to publish: $origin"
}

Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force

# A private, ignored file may provide machine-specific toolchain paths.
$localConfig = Join-Path $root '.shahin-local.ps1'
if (Test-Path -LiteralPath $localConfig -PathType Leaf) {
    . $localConfig
}

$setup = Join-Path $root 'setup_env.ps1'
if (!(Test-Path -LiteralPath $setup -PathType Leaf)) {
    throw 'setup_env.ps1 is missing from the repository.'
}
. $setup

$llvmRoot = $env:SHAHIN_LLVM_PREFIX
$w64Root = $env:SHAHIN_W64DEVKIT
if ([string]::IsNullOrWhiteSpace($llvmRoot) -or !(Test-Path (Join-Path $llvmRoot 'bin\lld-link.exe'))) {
    throw 'LLVM is not configured. Set SHAHIN_LLVM_PREFIX or place the LLVM toolchain under the workspace.'
}
if ([string]::IsNullOrWhiteSpace($w64Root) -or !(Test-Path (Join-Path $w64Root 'bin\gcc.exe'))) {
    throw 'w64devkit is not configured. Set SHAHIN_W64DEVKIT or place w64devkit under the workspace.'
}

function Invoke-ShahinChecks {
    Write-Host 'Running compiler-wide check...'
    & cargo check --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo check failed with exit code $LASTEXITCODE"
    }

    Write-Host 'Running ownership and security master gate...'
    & cargo test --locked --test ownership_security_master --no-fail-fast
    if ($LASTEXITCODE -ne 0) {
        throw "ownership/security master gate failed with exit code $LASTEXITCODE"
    }
}

$checksRun = $false

# Never overwrite an existing staged index owned by the user.
& git diff --cached --quiet
if ($LASTEXITCODE -ne 0) {
    throw 'The Git index already contains staged changes. Commit or unstage them before publishing.'
}

$statusBefore = @(& git status --porcelain --untracked-files=all)
Invoke-Git -GitArgs @('fetch', 'origin', 'development')

$remoteHead = (& git rev-parse --verify origin/development).Trim()
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($remoteHead)) {
    throw 'The remote development branch could not be resolved.'
}

# Fast-forward a clean checkout. Never rewrite or merge over a dirty worktree.
& git merge-base --is-ancestor origin/development HEAD
if ($LASTEXITCODE -ne 0) {
    if ($statusBefore.Count -eq 0) {
        Invoke-Git -GitArgs @('merge', '--ff-only', 'origin/development')
    }
    else {
        throw 'origin/development has advanced. Your changes are preserved; synchronize the branch before publishing.'
    }
}

$status = @(& git status --porcelain --untracked-files=all)
if ($status.Count -gt 0) {
    $stagedByScript = $false
    try {
        Invoke-Git -GitArgs @('add', '-A')
        $stagedByScript = $true

        $names = @(& git diff --cached --name-only)
        $blockedNames = @($names | Where-Object {
            $_ -match '(^|/)\.env($|\.)' -or
            $_ -match '\.(pem|pfx|p12|key)$' -or
            $_ -match '(^|/)(id_rsa|id_ed25519|\.netrc|\.npmrc|\.pypirc)$' -or
            $_ -match '(?i)credentials|secrets?'
        })
        if ($blockedNames.Count -gt 0) {
            throw "Sensitive-looking file paths are staged: $($blockedNames -join ', ')"
        }

        foreach ($name in $names) {
            $filePath = Join-Path $root $name
            if (Test-Path -LiteralPath $filePath -PathType Leaf) {
                if ((Get-Item -LiteralPath $filePath).Length -gt 50MB) {
                    throw "Refusing to publish a file larger than 50 MB: $name"
                }
            }
        }

        $stagedDiff = (& git diff --cached --no-ext-diff --unified=0) -join [Environment]::NewLine
        $secretPatterns = @(
            'gh[pousr]_[A-Za-z0-9_]{20,}',
            'github_pat_[A-Za-z0-9_]{20,}',
            'AKIA[0-9A-Z]{16}',
            '-----BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY-----'
        )
        foreach ($pattern in $secretPatterns) {
            if ($stagedDiff -match $pattern) {
                throw 'A credential-like value was detected in the staged diff. Review the change before publishing.'
            }
        }

        Invoke-Git -GitArgs @('diff', '--cached', '--check')

        Invoke-ShahinChecks
        $checksRun = $true

        Invoke-Git -GitArgs @('commit', '-m', $Message)
        $stagedByScript = $false
    }
    catch {
        if ($stagedByScript) {
            & git reset --mixed HEAD | Out-Null
        }
        throw
    }
}

$ahead = (& git rev-list --count origin/development..HEAD).Trim()
if ($LASTEXITCODE -ne 0) {
    throw 'Could not determine commits waiting to be published.'
}
if ([int]$ahead -eq 0) {
    Write-Host 'No unpublished commits. Nothing to push.'
    exit 0
}

if (!$checksRun) {
    Invoke-ShahinChecks
    $checksRun = $true
}

Write-Host "Publishing $ahead commit(s) to origin/development. main is never pushed by this script."
Invoke-Git -GitArgs @('push', '--set-upstream', 'origin', 'development')
$published = (& git rev-parse HEAD).Trim()
Write-Host "Published commit: $published"
