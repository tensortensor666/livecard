Set-StrictMode -Version Latest

function Get-LiveCardFullPath([string]$Path) {
    if ([string]::IsNullOrWhiteSpace($Path)) { throw '路径不能为空。' }
    [IO.Path]::GetFullPath($Path).TrimEnd([IO.Path]::DirectorySeparatorChar)
}

function Test-LiveCardPath([string]$Left, [string]$Right) {
    [string]::Equals((Get-LiveCardFullPath $Left), (Get-LiveCardFullPath $Right), [StringComparison]::OrdinalIgnoreCase)
}

function Update-LiveCardRegistration([string]$Path, [string]$Name, [string]$Arguments,
    [string]$SourceExecutable, [string]$TargetExecutable) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Path.Substring(6), $true)
    if ($null -eq $key) { return }
    try {
        $old = $key.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($old -isnot [string]) { return }
        $oldExecutable = if ($old -match '^\s*"([^"]+)"') { $Matches[1] } elseif ($old -match '^\s*(.+?\.exe)(?:\s|$)') { $Matches[1] } else { return }
        if (-not ((Test-LiveCardPath $oldExecutable $SourceExecutable) -or (Test-LiveCardPath $oldExecutable $TargetExecutable))) { return }
        $previous = [pscustomobject]@{ Path = $Path; Name = $Name; Value = $old; Kind = $key.GetValueKind($Name) }
        $key.SetValue($Name, ('"{0}" {1}' -f $TargetExecutable, $Arguments), [Microsoft.Win32.RegistryValueKind]::String)
        $previous
    } finally { $key.Dispose() }
}

function Initialize-LiveCardNative {
    if (-not ('LiveCardInstaller.Native' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
namespace LiveCardInstaller {
    public static class Native {
        private delegate bool EnumProc(IntPtr window, IntPtr param);
        [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc callback, IntPtr param);
        [DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr parent, EnumProc callback, IntPtr param);
        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
        [DllImport("user32.dll")] private static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr window);
        public static bool HasManagerWindow(int processId) {
            bool found = false;
            EnumWindows((window, param) => {
                uint owner;
                GetWindowThreadProcessId(window, out owner);
                if (owner == processId && IsWindowVisible(window) && !IsIconic(window)) {
                    var title = new StringBuilder(256);
                    GetWindowText(window, title, title.Capacity);
                    found |= title.ToString() == "LiveCard · 管理中心";
                }
                return true;
            }, IntPtr.Zero);
            return found;
        }
        public static bool RequestExit(int processId) {
            bool sent = false;
            EnumProc close = (window, param) => {
                uint owner;
                GetWindowThreadProcessId(window, out owner);
                if (owner == processId) {
                    var title = new StringBuilder(256);
                    GetWindowText(window, title, title.Capacity);
                    // 只关闭天气主窗口；关闭业务卡片会改变用户的卡片显隐偏好。
                    if (title.ToString() == "LiveCard · 天气") {
                        sent |= PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero);
                    }
                }
                return true;
            };
            EnumWindows((window, param) => {
                close(window, param);
                EnumChildWindows(window, close, param);
                return true;
            }, IntPtr.Zero);
            return sent;
        }
    }
}
'@
    }
}

function Stop-LiveCardProcess([string[]]$ExecutablePaths, [switch]$AllowRestart) {
    Initialize-LiveCardNative
    foreach ($app in @(Get-Process -Name livecard -ErrorAction SilentlyContinue)) {
        $appPath = $app.Path
        if ([string]::IsNullOrWhiteSpace($appPath)) { continue }
        if (-not @($ExecutablePaths | Where-Object { Test-LiveCardPath $_ $appPath }).Count) { continue }
        Write-Host "正在退出旧版 LiveCard：$appPath"
        if (-not [LiveCardInstaller.Native]::RequestExit($app.Id)) {
            $app.Refresh()
            if (-not $app.HasExited -and -not $AllowRestart) { throw '无法通知 LiveCard 正常退出，请从托盘退出后重试。' }
        }
        if (-not $app.WaitForExit(8000)) {
            if (-not $AllowRestart) { throw 'LiveCard 尚未退出，已取消更新，原程序保留。' }
            $current = Get-Process -Id $app.Id -ErrorAction SilentlyContinue
            if ($null -ne $current -and -not $current.HasExited) {
                if ([string]::IsNullOrWhiteSpace($current.Path) -or -not (Test-LiveCardPath $current.Path $appPath)) {
                    throw '进程路径发生变化，已取消重启。'
                }
                Write-Host '旧版未完成退出，正在重启已核对路径的 LiveCard；已保存数据仍保留在原目录。'
                Stop-Process -Id $current.Id -Force
                if (-not $current.WaitForExit(5000)) { throw '旧版进程仍未结束，已取消更新。' }
            }
        }
        $appPath
    }
}

function Start-LiveCard([string]$ExecutablePath, [string[]]$Arguments = @('--manager')) {
    Initialize-LiveCardNative
    $app = Start-Process -FilePath $ExecutablePath -ArgumentList $Arguments `
        -WorkingDirectory ([IO.Path]::GetDirectoryName($ExecutablePath)) -WindowStyle Normal -PassThru
    try { $null = $app.WaitForInputIdle(10000) } catch { }
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        $app.Refresh()
        if ($app.HasExited) { throw "LiveCard 启动失败，退出码：$($app.ExitCode)" }
        if ([LiveCardInstaller.Native]::HasManagerWindow($app.Id) -and $app.Responding) { return $app }
        [Threading.Thread]::Sleep(100)
    } while ([DateTime]::UtcNow -lt $deadline)
    throw 'LiveCard 未能打开管理中心。'
}
