# LiveCard · 桌面天气卡片

一个基于 **Rust + wgpu + egui** 的 Windows 桌面天气小组件。将实时天气、逐小时预报、未来五天天气和降水倒计时放在桌面上，并根据天气切换动态背景。

卡片嵌入 Windows 桌面，按下 **Win+D** 仍然可见，其他应用窗口可以覆盖它。通过系统托盘即可管理位置、天气来源、显示状态和开机启动。

## 功能

- **实时天气**：显示地点、当前温度、天气描述和当天最高 / 最低温度。
- **天气预报**：展示「现在 + 未来四个小时」以及包含今天的五天预报。
- **降水倒计时**：显示预计下雨、下雪或停止降水的时间，随时间更新。
- **动态场景**：支持晴、雨、雷阵雨、雾、多云、雪、阴、霾八种天气，包含雨滴、雪花、云层和无声闪电效果。
- **桌面常驻**：透明圆角、固定 360 × 405 物理像素；支持拖动并记住位置，不占用任务栏和 Alt+Tab。
- **托盘控制**：显示 / 隐藏、立即刷新、天气模拟、自动轮播和退出。
- **位置设置**：手动填写经纬度、导入彩云地图链接，或使用公网 IP 获取大致位置。
- **天气来源**：支持和风天气与彩云天气，可在设置中切换。
- **后台更新**：默认每 5 分钟刷新；隐藏时停止绘制，仍继续定时获取天气。
- **开机启动**：可选随当前 Windows 用户登录启动，默认关闭。

## 构建与运行

### 环境要求

- Windows 10 / 11，使用 Windows Explorer 桌面。
- 最新稳定版 [Rust](https://www.rust-lang.org/tools/install)，使用 MSVC 工具链。
- Visual Studio 或 [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)，安装「使用 C++ 的桌面开发」及 Windows SDK。
- 支持 wgpu 的显卡和驱动；真实天气功能需要联网。

当前项目主要面向 Windows。桌面嵌入、开机启动和中文系统字体加载均使用 Windows 专用实现，其他平台未提供完整支持。

### 从源码启动

在包含 `Cargo.toml` 的项目目录中打开 PowerShell：

```powershell
cargo build --release --locked
.\target\release\livecard.exe
```

也可以直接编译并运行：

```powershell
cargo run --release --locked
```

构建产物位于 `target/release/livecard.exe`。天气贴图和图标在编译时嵌入程序，运行时无需另外复制 `assets` 目录。

Windows 版本以图形程序运行，不创建控制台窗口。退出时请使用托盘菜单 **退出**。

## 首次使用

1. 启动程序。没有有效位置时，程序会自动打开设置窗口。
2. 在 **位置管理** 中填写地点名称、经度和纬度；也可以粘贴彩云地图链接后点击 **导入坐标**，或点击 **使用网络定位**。
3. 在 **天气服务** 中选择天气来源。使用和风天气时，需要填写自己的 API Host 和 API Key。
4. 在 **更新与提醒** 中设置刷新间隔，按需启用和风分钟级降水预报。
5. 点击 **保存并更新**，应用所有页面的设置并获取真实天气。

以后可通过 **右键托盘 → 位置设置…** 再次打开设置。关闭、取消或按 Esc 仅关闭设置窗口，天气卡片继续运行。

网络定位使用 [ipwho.is](https://ipwho.is/) 获取公网 IP 对应的大致位置，结果可能受代理出口影响；保存前请核对坐标。手动修改坐标或导入地图链接后，会自动关闭启动时重新网络定位。

## 天气服务

### 和风天气

在 **位置设置… → 天气服务 → 和风天气** 中填写：

| 配置项 | 说明 |
| --- | --- |
| API Host | 和风控制台「设置 → API Host」中的账号专属域名，格式为 `…qweatherapi.com`；也可粘贴带 `https://` 的域名地址 |
| API Key | 项目凭据中的 API Key，凭据 ID 不能代替 API Key |
| 分钟级降水预报 | 在「更新与提醒」中控制，默认开启；需要对应接口权限和位置覆盖 |
| 刷新间隔 | 5～60 分钟，默认 5 分钟 |

程序通过 `X-QW-Api-Key` 请求头认证，不在源码或可执行文件中内置个人密钥。API Host 必须使用账号专属域名，不支持旧的公共 `devapi.qweather.com` 地址。

使用的接口：

| 内容 | 接口 |
| --- | --- |
| 实况天气 | `/weather/v1/current` |
| 24 小时预报 | `/weather/v1/hourly` |
| 7 天预报 | `/weather/v1/daily` |
| 可选分钟级降水 | `/v7/minutely/5m` |

卡片从预报中选取未来四个小时和包含今天的五天，保留中文天气描述。分钟级接口按每条数据的实际时间计算倒计时，其预报粒度为 5 分钟。

分钟级接口未授权、无覆盖或请求失败时，仍显示实况、小时和每日预报，并提示 **分钟级预报暂不可用**。卡片底部显示「和风天气」，悬停可查看接口返回的归因和许可信息。

每轮更新请求 3 个基础接口，开启分钟预报后最多请求 4 个。按 5 分钟间隔连续运行 31 天估算：

| 设置 | 预计请求数 / 月 |
| --- | ---: |
| 关闭分钟预报 | 26,784 |
| 开启分钟预报 | 35,712 |

同一次运行中，和风请求在 5 分钟内不会重复发送。重启程序、重新保存设置、运行联网验证及账号内其他应用会增加调用量。免费额度和价格以 [和风天气官方定价](https://dev.qweather.com/docs/finance/pricing/) 及账号控制台为准。

### 彩云天气

彩云天气是默认来源，在当前设置界面中无需填写 API Key。它沿用彩云天气公开网页的 ticket / 网关链路，并非用户自配密钥的官方 API 接入；可用性取决于上游网页服务。

刷新间隔支持 1～60 分钟，默认 5 分钟；分钟级降水预报随天气更新获取。上游不可用时，可稍后刷新或在设置中切换和风天气。

## 日常操作

| 操作 | 方法 |
| --- | --- |
| 移动卡片 | 拖动卡片，位置自动保存 |
| 显示 / 隐藏卡片 | 右键托盘 → 显示 / 隐藏 |
| 恢复隐藏的卡片 | 左键单击或双击托盘图标 |
| 修改位置与天气来源 | 右键托盘 → 位置设置… |
| 获取真实天气 | 右键托盘 → 立即刷新 / 使用真实天气 |
| 预览动态场景 | 右键托盘 → 模拟天气 → 选择天气 |
| 自动切换场景 | 模拟天气 → 自动轮播（每 6 秒） |
| 启用 / 关闭开机启动 | 右键托盘 → 开机启动 |
| 退出程序 | 右键托盘 → 退出 |

选择模拟天气后，卡片标注 **模拟天气 · 演示数据**，并停留在所选场景；手动选择天气会停止自动轮播。通过 **立即刷新** 或 **使用真实天气** 可恢复实况。

开机启动记录当前可执行文件的绝对路径。移动程序后，请重新勾选开机启动；登录后恢复真实天气和已保存的位置。

## 降水提醒与数据状态

卡片内会显示类似以下提醒：

- `约8分钟后下雨`
- `正在下雨 · 约12分钟后停`
- `约12分钟后可能下雪`
- `未来2小时暂无降水`

提醒取决于天气服务返回的降水数据；未来降雪使用「可能下雪」措辞。数据过期时显示 **降水预报待更新**，缺失时显示 **分钟级预报暂不可用**。当前提醒仅显示在卡片内，没有系统通知、弹窗或声音。

天气请求在后台执行，每个请求超时为 15 秒。更新失败时保留上次成功数据并显示失败状态；首次获取失败时，温度显示 `--`。状态栏显示更新时间，真实天气模式不会用演示温度补齐缺失数据。

## 本地配置

| 文件 | 用途 |
| --- | --- |
| `%APPDATA%\RainReminder\settings.json` | 位置、天气来源、刷新间隔、网络定位开关及和风凭据 |
| `%APPDATA%\RainReminder\widget-position.json` | 卡片在桌面上的位置 |

建议通过设置窗口修改配置。API Key 在界面中默认隐藏，但在本地 JSON 中以明文保存；请勿将个人配置提交到公开仓库。

兼容旧版 RainReminder：首次运行且没有新配置时，会尝试读取编译时项目目录上一级的 `config.json` 中的 `lat`、`lon` 和 `place`。独立使用 LiveCard 时，直接在设置窗口中配置位置即可。

## 开发与验证

### 测试

```powershell
cargo test --release --locked
```

现有测试覆盖位置与配置校验、天气类型映射、跨午夜预报、数据缺失处理、降水倒计时，以及雷雨场景状态。

### 场景预览

```powershell
# 每 6 秒切换一次天气场景
.\target\release\livecard.exe --demo-scenes

# 固定显示雷阵雨演示
.\target\release\livecard.exe --weather 2

# 使用独立窗口检查卡片
.\target\release\livecard.exe --inspect-window --weather 0
```

`--weather` 的索引对应如下：

| 索引 | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 天气 | 晴 | 小雨 | 雷阵雨 | 雾 | 多云 | 小雪 | 阴 | 霾 |

### 内置验证参数

以下参数均传给 `livecard.exe`。GPU 和桌面验证需要可交互的 Windows 图形环境，不适合直接在无桌面的 CI 中运行。

| 参数 | 检查内容 |
| --- | --- |
| `--verify-rounding` | 读取 GPU 输出，检查圆角透明像素并保存 `verified-widget.png` |
| `--verify-tray` | 检查托盘隐藏、恢复和重复显示 |
| `--verify-scenes` | 检查八种模拟场景、菜单状态与自动轮播 |
| `--verify-thunder` | 检查雷雨闪光、闪电线条和透明圆角，保存雷雨截图 |
| `--verify-settings` | 检查设置窗口，保存天气、位置和更新三个页面的截图 |
| `--verify-settings --verify-settings-compact` | 检查较小的设置窗口，保存带 `-compact` 后缀的截图 |
| `--verify-desktop` | 检查桌面挂载、窗口样式、移动和位置保存 |
| `--verify-desktop-screen --verify-rounding` | 对照屏幕像素与 GPU 输出；运行前需回到桌面 |
| `--verify-live` | 使用已保存的配置验证真实天气接口，需要联网 |
| `--verify-real` | 验证真实天气数据的 GPU 渲染与透明圆角，需要联网 |
| `--verify-network` | 验证公网 IP 定位，需要联网 |
| `--verify-autostart` | 通过临时注册表项验证开机启动逻辑，结束后清理临时项 |
| `--settings` | 启动时直接打开设置窗口 |

例如：

```powershell
.\target\release\livecard.exe --verify-tray --verify-rounding
.\target\release\livecard.exe --verify-settings
.\target\release\livecard.exe --verify-live
```

验证截图保存在当前工作目录。由于程序不创建控制台，需要查看输出和退出码时，可使用 PowerShell 重定向：

```powershell
$process = Start-Process -FilePath .\target\release\livecard.exe `
    -ArgumentList '--verify-tray', '--verify-rounding' `
    -Wait -PassThru `
    -RedirectStandardOutput output.log `
    -RedirectStandardError error.log
$process.ExitCode
Get-Content output.log, error.log
```

## 项目结构

| 路径 | 内容 |
| --- | --- |
| `src/main.rs` | 应用主循环、GPU 渲染、天气场景和托盘交互 |
| `src/weather_data.rs` | 配置读写、网络定位、彩云天气与降水提醒 |
| `src/qweather.rs` | 和风天气认证、请求、预报解析与归因 |
| `src/location_ui.rs` | 天气服务、位置管理和更新设置界面 |
| `src/settings_window.rs` | 独立设置窗口与 GPU 截图 |
| `src/desktop.rs` | Windows 桌面挂载、透明窗口和位置保存 |
| `src/autostart.rs` | Windows 开机启动设置与校验 |
| `src/thunder.rs` | 雷阵雨闪电效果 |
| `assets/hw/` | 天气动画贴图 |
| `assets/icons/` | 天气图标 |
| `build.rs` / `app.manifest` | Windows 清单嵌入、系统兼容性和 DPI 声明 |

## 常见问题

**找不到卡片？** 先按 Win+D 回到桌面，再点击托盘图标恢复显示。卡片位于桌面层，其他应用可以覆盖它。也可用 `--inspect-window --weather 0` 检查独立窗口的显示情况。

**按 Esc 没有退出？** 正常桌面模式下 Esc 不退出应用，请使用托盘菜单 **退出**。独立检查窗口模式下可以按 Esc 退出。

**天气不更新？** 核对位置、网络连接和天气来源。和风模式还需核对 API Host、API Key、权限与额度；同一次运行中的手动刷新也受 5 分钟请求间隔限制。

**显示「分钟级预报暂不可用」？** 当前天气来源没有返回有效分钟数据，可能与权限、覆盖范围或服务状态有关；不代表未来没有降水。

**编译时找不到 `link.exe`？** 安装 Visual Studio Build Tools 的 C++ 桌面开发组件和 Windows SDK，并确认使用 MSVC Rust 工具链。

**中文显示异常？** 程序优先加载 Windows 的微软雅黑字体，失败时尝试等线；请确认系统中存在相应字体。

## 许可证与第三方内容

当前项目尚未提供 `LICENSE` 文件。天气数据、归因信息及图标、动画素材的使用应遵循各自提供方的条款；天气服务的许可不等同于本项目源码的许可。
