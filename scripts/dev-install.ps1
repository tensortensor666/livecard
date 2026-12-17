[CmdletBinding()]
param(
    [string]$InstallDirectory = (Join-Path $env:LOCALAPPDATA 'Programs\LiveCard'),
    [switch]$NoStart
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'install-common.ps1')
$project = Split-Path $PSScriptRoot -Parent
$source = Join-Path $project 'target\release\livecard.exe'
$stopped = @()
Push-Location $project
try {
    & cargo test --locked 2>&1 | ForEach-Object { Write-Host $_ }
    if ($LASTEXITCODE -ne 0) { throw '测试未通过，取消构建和安装。' }
    # Windows 不能覆盖正在运行的构建产物；测试通过后才退出开发版。
    $stopped = @(Stop-LiveCardProcess @($source) -AllowRestart)
    & cargo build --release --locked 2>&1 | ForEach-Object { Write-Host $_ }
    if ($LASTEXITCODE -ne 0) { throw '构建未通过，取消安装。' }
    & (Join-Path $PSScriptRoot 'verify-install.ps1') -SourceExecutable $source
    & (Join-Path $PSScriptRoot 'install.ps1') -SourceExecutable $source -InstallDirectory $InstallDirectory -NoStart:$NoStart
} catch {
    if ($stopped.Count -gt 0 -and -not $NoStart -and (Test-Path -LiteralPath $source -PathType Leaf)) {
        if (-not @(Get-Process -Name livecard -ErrorAction SilentlyContinue).Count) { $null = Start-LiveCard $source }
    }
    throw
} finally { Pop-Location }
