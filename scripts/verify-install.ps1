[CmdletBinding()]
param([string]$SourceExecutable = (Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\livecard.exe'))
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'install-common.ps1')
$project = Get-LiveCardFullPath (Split-Path $PSScriptRoot -Parent)
$fixture = Join-Path $project ('target\install-tests-' + [guid]::NewGuid().ToString('N'))
$registryName = 'Software\LiveCardInstallerTests_' + [guid]::NewGuid().ToString('N')
$registryPath = 'HKCU:\' + $registryName
$checks = 0
function Assert-Install([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
    $script:checks++
}
try {
    $null = New-Item -ItemType Directory -Path $fixture
    $source = Join-Path $fixture '安装源 livecard.exe'
    Copy-Item -LiteralPath $SourceExecutable -Destination $source
    $install = Join-Path $fixture '固定安装 目录'
    $desktop = Join-Path $fixture '桌面'
    $programs = Join-Path $fixture '开始菜单'
    $parameters = @{ SourceExecutable = $source; InstallDirectory = $install; DesktopDirectory = $desktop
        StartMenuDirectory = $programs; NoStart = $true; SkipRegistration = $true }
    $installer = Join-Path $PSScriptRoot 'install.ps1'
    $result = & $installer @parameters
    $hash = (Get-FileHash -LiteralPath $source).Hash
    Assert-Install ((Get-FileHash -LiteralPath $result.Executable).Hash -eq $hash) '首次安装内容不一致。'
    $shell = New-Object -ComObject WScript.Shell
    try {
        foreach ($path in @($result.DesktopShortcut, $result.StartMenuShortcut)) {
            $link = $shell.CreateShortcut($path)
            try {
                Assert-Install (Test-LiveCardPath $link.TargetPath $result.Executable) '快捷方式指向错误。'
                Assert-Install ($link.Arguments -eq '--manager') '快捷方式没有打开管理中心。'
                Assert-Install (Test-LiveCardPath $link.WorkingDirectory $install) '快捷方式工作目录错误。'
            } finally { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($link) }
        }
    } finally { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($shell) }
    $sentinel = Join-Path $install '用户自存文件.txt'
    [IO.File]::WriteAllText($sentinel, '保留')
    # PE 末尾添加合法 overlay，得到不同哈希的可运行程序，验证真正的替换和备份。
    $stream = [IO.File]::Open($source, [IO.FileMode]::Append)
    try { $stream.WriteByte(42) } finally { $stream.Dispose() }
    $newHash = (Get-FileHash -LiteralPath $source).Hash
    $null = & $installer @parameters
    Assert-Install ((Get-FileHash -LiteralPath $result.Executable).Hash -eq $newHash) '更新没有替换程序。'
    Assert-Install ((Get-FileHash -LiteralPath (Join-Path $install 'livecard.previous.exe')).Hash -eq $hash) '没有保留上一版。'
    $null = & $installer @parameters
    Assert-Install ((Get-FileHash -LiteralPath $result.Executable).Hash -eq $newHash) '重复安装不一致。'
    Assert-Install ([IO.File]::ReadAllText($sentinel) -eq '保留') '安装覆盖了无关文件。'
    $manifest = Join-Path $install 'install.json'
    $manifestHash = (Get-FileHash -LiteralPath $manifest).Hash
    $shortcutHash = (Get-FileHash -LiteralPath $result.StartMenuShortcut).Hash
    $badDesktop = Join-Path $fixture '不是文件夹'
    [IO.File]::WriteAllText($badDesktop, '文件')
    # 再次更换源，制造替换完成后的快捷方式失败，检查完整回滚。
    $stream = [IO.File]::Open($source, [IO.FileMode]::Append)
    try { $stream.WriteByte(43) } finally { $stream.Dispose() }
    $parameters.DesktopDirectory = $badDesktop
    $failed = $false
    try { $null = & $installer @parameters } catch { $failed = $true; Write-Host "预期安装失败：$($_.Exception.Message)" }
    Assert-Install $failed '无效快捷方式目录没有报错。'
    Assert-Install ((Get-FileHash -LiteralPath $result.Executable).Hash -eq $newHash) '失败后未恢复原程序。'
    Assert-Install ((Get-FileHash -LiteralPath $manifest).Hash -eq $manifestHash) '失败后未恢复安装记录。'
    Assert-Install ((Get-FileHash -LiteralPath $result.StartMenuShortcut).Hash -eq $shortcutHash) '失败后未恢复快捷方式。'
    Assert-Install (-not (Test-Path -LiteralPath (Join-Path $install 'livecard.next.exe'))) '失败后遗留暂存程序。'
    $parameters.DesktopDirectory = $desktop
    $invalid = Join-Path $fixture 'invalid.exe'
    [IO.File]::WriteAllText($invalid, '无效程序')
    $parameters.SourceExecutable = $invalid
    $failed = $false
    try { $null = & $installer @parameters } catch { $failed = $true }
    Assert-Install $failed '没有拒绝无效安装源。'
    Assert-Install ((Get-FileHash -LiteralPath $result.Executable).Hash -eq $newHash) '无效源改变了已安装程序。'
    $parameters.SourceExecutable = $source
    $parameters.InstallDirectory = Join-Path $env:APPDATA 'RainReminder'
    $failed = $false
    try { $null = & $installer @parameters } catch { $failed = $true }
    Assert-Install $failed '没有拒绝用户数据目录。'
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($registryName)
    try {
        $key.SetValue('Run', ('"{0}" --autostart' -f $source))
        $key.SetValue('Approved', [byte[]]@(3, 0, 0, 0), [Microsoft.Win32.RegistryValueKind]::Binary)
        $changed = @(Update-LiveCardRegistration $registryPath 'Run' '--autostart' $source $result.Executable)
        Assert-Install ($changed.Count -eq 1) '没有迁移已有开机启动路径。'
        Assert-Install ($key.GetValue('Run') -eq ('"{0}" --autostart' -f $result.Executable)) '开机启动新路径错误。'
        Assert-Install ($key.GetValue('Approved')[0] -eq 3) '改变了系统禁用状态。'
        $key.DeleteValue('Run')
        $null = Update-LiveCardRegistration $registryPath 'Run' '--autostart' $source $result.Executable
        Assert-Install ($null -eq $key.GetValue('Run')) '安装意外启用了开机启动。'
        $key.SetValue('Run', '"C:\Other App\livecard.exe" --autostart')
        $null = Update-LiveCardRegistration $registryPath 'Run' '--autostart' $source $result.Executable
        Assert-Install ($key.GetValue('Run') -eq '"C:\Other App\livecard.exe" --autostart') '覆盖了其他安装的启动项。'
        $key.DeleteValue('Run')
        $key.DeleteValue('Approved')
    } finally { $key.Dispose() }
    Write-Host "安装验证通过：$checks 项检查；首次安装、中文空格路径、重复更新、备份、失败回滚、快捷方式、开机启动状态与数据目录保护。"
} finally {
    # 注册表仅删除本次创建的空测试项，不递归删除。
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($registryName, $true)
    if ($null -ne $key) {
        try { foreach ($name in $key.GetValueNames()) { $key.DeleteValue($name) } } finally { $key.Dispose() }
        [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey($registryName, $false)
    }
    # 删除前验证解析后的绝对路径位于本项目 target 内。
    if (Test-Path -LiteralPath $fixture) {
        $resolved = (Resolve-Path -LiteralPath $fixture).Path
        $allowed = (Get-LiveCardFullPath (Join-Path $project 'target')) + '\'
        if (-not $resolved.StartsWith($allowed, [StringComparison]::OrdinalIgnoreCase)) { throw '测试目录超出项目 target，拒绝清理。' }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
