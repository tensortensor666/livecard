# 当前用户安装；也可在解压后的发布包中直接运行。
[CmdletBinding()]
param(
    [string]$SourceExecutable,
    [string]$InstallDirectory = (Join-Path $env:LOCALAPPDATA 'Programs\LiveCard'),
    [string]$DesktopDirectory = [Environment]::GetFolderPath('Desktop'),
    [string]$StartMenuDirectory = [Environment]::GetFolderPath('Programs'),
    [switch]$NoStart,
    [switch]$SkipRegistration
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'install-common.ps1')
if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) { throw '安装脚本仅支持 Windows。' }
if (-not $SourceExecutable) {
    $packaged = Join-Path (Split-Path $PSScriptRoot -Parent) 'livecard.exe'
    $SourceExecutable = if (Test-Path -LiteralPath $packaged -PathType Leaf) { $packaged } else {
        Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\livecard.exe'
    }
}
$source = Get-LiveCardFullPath $SourceExecutable
$install = Get-LiveCardFullPath $InstallDirectory
$data = Get-LiveCardFullPath (Join-Path $env:APPDATA 'RainReminder')
if ($install -eq [IO.Path]::GetPathRoot($install).TrimEnd('\') -or
    (Test-LiveCardPath $install $data) -or
    $install.StartsWith($data + '\', [StringComparison]::OrdinalIgnoreCase) -or
    $data.StartsWith($install + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw '安装目录不能是磁盘根目录，也不能与用户数据目录重叠。'
}
$file = Get-Item -LiteralPath $source
if ($file.PSIsContainer -or $file.VersionInfo.ProductName -ne 'LiveCard' -or $file.VersionInfo.OriginalFilename -ne 'livecard.exe') {
    throw '安装源不是有效的 LiveCard 程序。'
}
$sourceHash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
$target = Join-Path $install 'livecard.exe'
$staged = Join-Path $install 'livecard.next.exe'
$backup = Join-Path $install 'livecard.previous.exe'
$manifest = Join-Path $install 'install.json'
$shortcutPaths = @(
    (Join-Path (Get-LiveCardFullPath $DesktopDirectory) 'LiveCard.lnk'),
    (Join-Path (Get-LiveCardFullPath $StartMenuDirectory) 'LiveCard.lnk')
)
$ownedFiles = @($manifest) + $shortcutPaths
$snapshots = @{}
$mutex = [Threading.Mutex]::new($false, 'Local\LiveCard.Install')
$locked = $false
$replaced = $false
$firstInstall = -not (Test-Path -LiteralPath $target -PathType Leaf)
$stopped = @()
$registryChanges = @()
$started = $null
$launchAttempted = $false

try {
    try { $locked = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $locked = $true }
    if (-not $locked) { throw '另一个 LiveCard 安装正在进行。' }
    foreach ($path in $ownedFiles) {
        $snapshots[$path] = if (Test-Path -LiteralPath $path -PathType Leaf) { [IO.File]::ReadAllBytes($path) } else { $null }
    }
    $null = New-Item -ItemType Directory -Path $install -Force
    if (-not (Test-LiveCardPath $source $target)) {
        Copy-Item -LiteralPath $source -Destination $staged -Force
        if ((Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash -ne $sourceHash) { throw '复制后的程序校验失败。' }
    }
    # 校验复制完整性后才退出旧版；不结束其他目录中的同名程序。
    $stopped = @(Stop-LiveCardProcess @($source, $target) -AllowRestart)
    if (-not (Test-LiveCardPath $source $target)) {
        if ($firstInstall) { [IO.File]::Move($staged, $target) } else { [IO.File]::Replace($staged, $target, $backup, $true) }
        $replaced = $true
    }
    if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $sourceHash) { throw '安装后的程序校验失败。' }
    $shell = New-Object -ComObject WScript.Shell
    try {
        foreach ($path in $shortcutPaths) {
            $null = New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($path)) -Force
            $shortcut = $shell.CreateShortcut($path)
            try {
                $shortcut.TargetPath = $target
                $shortcut.Arguments = '--manager'
                $shortcut.WorkingDirectory = $install
                $shortcut.IconLocation = "$target,0"
                $shortcut.Description = 'LiveCard · 天气、待办与攒钱桌面卡片'
                $shortcut.Save()
            } finally { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($shortcut) }
        }
    } finally { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($shell) }
    if (-not $SkipRegistration) {
        $registryChanges += @(Update-LiveCardRegistration 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' 'RainReminderLiveCard' '--autostart' $source $target)
        $registryChanges += @(Update-LiveCardRegistration 'HKCU:\Software\Classes\livecard-weather\shell\open\command' '' '--show' $source $target)
        # 不更改 StartupApproved，保留任务管理器中的启用/禁用状态。
    }
    [ordered]@{
        format = 1; version = $file.VersionInfo.ProductVersion; sha256 = $sourceHash
        installed_at = [DateTime]::UtcNow.ToString('o'); executable = $target; data_directory = $data
    } | ConvertTo-Json | Set-Content -LiteralPath $manifest -Encoding UTF8
    if (-not $NoStart) { $launchAttempted = $true; $started = Start-LiveCard $target }
    Write-Host "LiveCard 已安装：$target"
    Write-Host "用户数据保留在：$data"
    [pscustomobject]@{
        Executable = $target; Version = $file.VersionInfo.ProductVersion; Hash = $sourceHash
        DesktopShortcut = $shortcutPaths[0]; StartMenuShortcut = $shortcutPaths[1]
        ProcessId = if ($null -ne $started) { $started.Id } else { $null }
    }
} catch {
    $failure = $_
    if ($locked) {
        if ($launchAttempted) { $null = Stop-LiveCardProcess @($target) }
        foreach ($change in $registryChanges) {
            $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($change.Path.Substring(6), $true)
            try { $key.SetValue($change.Name, $change.Value, $change.Kind) } finally { $key.Dispose() }
        }
        foreach ($path in $ownedFiles) {
            if ($null -ne $snapshots[$path]) { [IO.File]::WriteAllBytes($path, $snapshots[$path]) }
            elseif (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force }
        }
        if ($replaced) {
            if ($firstInstall) { Remove-Item -LiteralPath $target -Force }
            else { [IO.File]::Replace($backup, $target, $staged, $true) }
        }
        if ($stopped.Count -gt 0 -and -not $NoStart) {
            $restore = if (Test-Path -LiteralPath $target -PathType Leaf) { $target } else { $source }
            $null = Start-LiveCard $restore
        }
    }
    throw $failure
} finally {
    if ($locked) {
        if (Test-Path -LiteralPath $staged -PathType Leaf) { Remove-Item -LiteralPath $staged -Force }
        $mutex.ReleaseMutex()
    }
    $mutex.Dispose()
}
