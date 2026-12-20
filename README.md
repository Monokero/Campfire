# 篝火 Campfire

Windows x64 桌面预览版 0.5.0-preview.4。第一款游戏适配器是《流放之路：降临》国服。工作台和核心进程分离，支持本地只读日志感知、手动报点和离线引导。设计与后续计划见 [方案](docs/design.md)，体验步骤见 [试用说明](docs/START.txt)。

**[下载 Windows x64 正式版](https://github.com/Monokero/Campfire/releases/latest/download/Campfire-windows-x64.zip)** · [更新记录](https://github.com/Monokero/Campfire/releases) · [地图手册](docs/poe2-act1-2.md)

## 置顶清单预览

本地预览包独立解压，不自动更新。若有旧版在运行，等方便结束本局时在旧版托盘选择「完全退出」，再双击新版 `campfire.exe`。只关闭窗口会保留旧后台。

**点工作台中间地图图景右上角的「置顶清单」。** 营地里游戏浮窗自动隐藏，这个按钮仍可打开。面板会说明显示条件，也能切换「在游戏中自动显示」、试用浮窗和查看全部地图。顶栏左右两个侧栏按钮分别控制「冒险与地图」和「提醒依据与记录」。悬停或用 Tab 键聚焦图标可查看提示。

在「浮窗显示类别」中选择要看的目标。默认显示 **必拿** 和 **推荐**。必拿固定保留，推荐、可选、探索可单独开关。设置保存在本机，完整地图清单始终保留全部类别。

不用进游戏，点「试用浮窗」就能看克斯的两项默认目标，点「结束演示」退出。也可双击独立的 `克斯清单演示.exe` 启动或结束演示。每次演示使用独立临时档案和默认类别，可以与旧版并行。拖动标题可移动，轻点标题可折叠。点一行完成，5 秒内再点原行可撤销。

真实游戏沿用本机进度，请先选对档案。游戏在前台且实时日志确认进入有待办的地图时，才会自动显示清单。建议使用窗口化或无边框模式，独占全屏尚待验证。

## 第一次使用

1. 将压缩包里的全部文件解压到自己有写入权限的独立文件夹，双击 `campfire.exe`。请保留同目录的后台程序与随附说明。需要 Windows 10/11 x64 和 Microsoft Edge WebView2，更新功能使用系统自带的 Windows PowerShell 5.1。
2. 在 WeGame 启动游戏。看到「日志监听中」后，试着切一次地图，再问「我现在在哪？」。每位玩家的进度、设置和对话均留在自己的电脑上。
3. 结束本局会清空临时对话与约定，已勾选的地图奖励保留。

## 更新

官方便携版在启动时及后台每隔约 3 分钟向 GitHub Releases 检查稳定版。发现新版时自动下载到当前用户的本地缓存，校验发布签名、文件长度与 SHA-256。请求不附带游戏日志、角色或对话。GitHub 不可达时仍能玩，稍后会重试。

新版就绪后，底栏与托盘会提示。只有在工作台选择「更新并重启」并确认后才会替换文件、结束本局并重开篝火。选「稍后再说」或完全退出均不会安装。设环境变量 `CAMPFIRE_UPDATES=off` 后重新启动可禁用检查。自行构建的开发版默认不检查。构建和签名步骤见 [版本发布说明](docs/release.md)。

## 系统托盘

从 preview.4 起，完整包的 `campfire.exe` 把预览版放到 `%LOCALAPPDATA%\Campfire\app-preview`，稳定版使用独立的 `app` 目录。下次解压到其他地方也从固定目录启动，旧入口不会降级新版。替换前请完全退出篝火。直接运行开发目录或单独复制后台程序不会走此入口。

首次迁移后 Windows 可能需要重新拖一次图标。后续同一安装目录沿用同一图标 GUID，演示与测试身份独立。篝火不改 Windows 固定偏好。未签名程序的 GUID 受[可执行文件路径限制](https://learn.microsoft.com/windows/win32/api/shellapi/ns-shellapi-notifyicondataw#troubleshooting)，请勿手动移动固定目录。

启动后在 Windows 任务栏右下角找橙色篝火图标，也可以展开「∧」查看。左键打开或唤回工作台，右键可静音、恢复主动提醒或完全退出。关闭工作台后图标保留，后台按当前设置继续运行。完全退出会结束本局，已勾选的地图进度仍保存在本机。

## 地图知识与遗漏核对

打开「全部 50 图」，按章节选择或跨章搜索「猎场」「4级宝石」「驱灵祭坛」。前两章 40 张图有可勾选目标，共 64 项，其中 27 项与宝石有关。浮窗默认覆盖两章各 12 张图，共 32 项。

| 类别 | 数量 | 示例 |
|---|---:|---|
| 必拿 | 9 | 猎场巨鸦的专精之书，克斯女王的专精之书 |
| 推荐 | 23 | 猎场驱灵祭坛的 4 级技能宝石、树精法阵的 1 级辅助宝石，克斯的部族遗物 |
| 可选 | 17 | 克斯荒废的殿堂里的项链 |
| 探索 | 15 | 隐藏机关、赛季战场和待核实事件 |

永久和推荐进度分开统计。回城自动核对只针对本局去过的常规永久奖励。其他目标可手动标记「还没领」来安排提醒。只进图或击败首领都不能确认已领取。参见[逐图手册、领取步骤和资料来源](docs/poe2-act1-2.md)。清单、填报与问答均可离线使用，点资料链接才打开浏览器。

data/poe2-cn.json 是版本化知识库。更新它后运行 node scripts/atlas-doc.cjs 生成手册，并重新编译 Rust 和前端。crates/core/src/journal.rs 处理匹配、进度、候选和引导。src/Atlas.tsx 提供清单。地图名和区域代码都匹配才能建立本局访问记录，点数和击败日志一律不推定奖励状态。

### 角色档案

点左栏「地图清单」下的名字或档案编号，也可在「全部 50 图」右上角进入。先选有进度的旧档，点近期记录里的角色或手填全名关联。手选会固定当前档案，点「我在玩这个角色」即可确认并恢复自动识别。没有候选也可以新建空档。「解除关联」保留本档勾选。切换后会清掉之前的对话、约定和旧地图，等下次进图再显示浮窗。

默认自动切换。重启或登录后，已关联的档案先显示「待确认」，暂停勾选，防止写错角色。已关联名字的新升级记录可触发切档。陌生升级只列为候选。同一角色紧邻的阵亡和击败详情可自动关联空档，没有空档会另建。上述规则来自本机国服样本，客户端没有提供可靠的当前角色 ID。队友进出记录用于排除他人，组队、改名或重用同名角色时请核对。

档案保存在 `%LOCALAPPDATA%\Campfire\v1\poe2-progress-v3.json`。若不存在，按 v2、v1 顺序读取旧版三份档案及设置，第一次有效修改才写 v3。旧档保留。回退旧版后两边进度独立，不能自动合并。

浮窗类别偏好单独保存在 `checklist-priorities-v1.json`。进度文件不可读时，原文件保留并提示保存失败。新一局或退出不清除勾选，选择「待核对」可撤销单项记录。测试会话用 `CAMPFIRE_DATA_DIR` 隔离。

## 实时感知

启动时只在本机固定盘检查 `\WeGameApps\rail_apps\流放之路：降临(2002052)\logs\Client.txt`，多个副本时优先读取最近写入的文件。自定义安装目录可以通过环境变量 `CAMPFIRE_POE2_LOG` 指定完整日志路径，设为 `off` 可暂停启动。左侧「暂停监听」在本次后台会话生效，暂停期间可手动报点。重新启用只回顾历史，跳过停用期间的提醒。设置 `CAMPFIRE_DATA_DIR` 的测试会话默认暂停。

启动时最多检查最后 512 KiB。右侧单列监听前最近 4 条摘要，不加入本局计数。切图自动撤销播报，只有加载完成的克里费尔营地、阿杜拉的商队与众神高原能触发自动回城。确认满 8 秒才检查约定、手动奖励提醒、同区多次阵亡和地图核对。其余区域一律不作安全区。手动报点可补充或覆盖位置，后续新切图会恢复自动感知。

角色名、职业与等级仅用于本机档案和界面，未关联候选只在内存保留。聊天、日志原文、服务器地址和日志里的角色名不会进入对话、日志摘要、更新或模型请求。选择本机模型后只分享普通对话和阵亡次数。自动阵亡统计仅采纳匹配当前角色的成对记录，也可点「我阵亡了」补记。输入「我在哪」「我几级了」或「刚才发生了什么」可本地回看。

## 开始

打开本地预览目录 `release/Campfire-0.5.0-preview.4` 中的 `campfire.exe`，保留同目录所有文件。关闭窗口只关前端。用右上角电源按钮或托盘菜单完全退出。预览包未签名，不安装系统服务，不设置自启动。

| 路径 | 职责 |
|---|---|
| crates/core/src/engine.rs | 本地规则、状态、计时、暂停和事件记录 |
| crates/core/src/poe2.rs | 第一个游戏适配器及中文引导内容 |
| crates/core/src/poe2/log.rs、watch.rs | 国服系统行解码、加载配对、本地日志增量读取 |
| crates/core/src/voice.rs | 可选 Windows SAPI 主动提醒朗读 |
| crates/core/src/tray.rs、crates/protocol/src/desktop.rs | Windows 托盘图标、菜单和同一会话的工作台定位 |
| crates/core/src/model.rs | 可选本机 Ollama 自由问答，不得操作游戏 |
| crates/protocol | 消息类型、回环端口发现与本机客户端 |
| src-tauri | Tauri 2 窗口生命周期、启动和连接后台 |
| src | React + TypeScript 三栏工作台 |

## 本地构建

依赖 Windows x64、MSVC C++ 构建工具和 Windows SDK、WebView2、Node.js 22.12+ 或 24、Rust stable MSVC。仓库外的新检出需要自行提供工具链。此电脑的 Rust 位于被忽略的 `.tools` 目录，脚本只在进程内设置路径。构建前请完全退出当前便携版。

```powershell
npm.cmd run desktop
.\portable\campfire.exe
```

构建脚本依次执行 npm ci、TypeScript 检查、Vite 构建、Rust 核心测试和 release 构建。已安装前端依赖时可运行 `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1 -SkipInstall`。Rust 直接使用 Cargo 和 tauri-build 嵌入 dist。浏览器单开 Vite 不具备 Tauri IPC。锁文件均已提交。

## 运行与验证

### 本地预览包

在项目根目录使用 PowerShell 7.2 或更新版本。先安装锁定的 npm 依赖，配置好 Rust 和 MSVC，再构建工作台与后台。以下步骤只使用 `target/release` 成品，不替换现有 `portable`。预览包不签名，也不会上传。

```powershell
npm.cmd ci
npm.cmd run build
cargo build --release --workspace --locked
pwsh -NoProfile -File scripts/overlay-smoke.ps1 -Bin target/release -AllMaps
pwsh -NoProfile -File scripts/package-preview.ps1
```

打包脚本使用 Windows 的 .NET Framework 4.x 编译器将 `scripts/KethDemo.cs` 编译成无控制台入口，输出 `release/Campfire-0.5.0-preview.4` 和同名 ZIP。已有同名产物时停止，保留原文件。脚本会解压后以 `--self-test` 隐藏启动一次，检查模拟克斯日志、两项默认目标、禁更新、朗读关闭和演示进程退出。可用 `pwsh -NoProfile -File scripts/package-preview.ps1 -CheckOnly` 复验已打包的文件。检查过程不会启动游戏或调用真实档案的后台。

### 其他检查

`pwsh -NoProfile -File scripts/tray-smoke.ps1 portable` 在交互式 Windows 桌面上启动隔离的测试后台。脚本向测试实例发送托盘回调，核验图标注册、打开、最小化恢复、关窗驻留、静音、重开和完全退出。回调消息号与窗口类名来自当前锁定的 tray-icon 版本，升级该依赖时需重新核对。

`node scripts/log-smoke.cjs` 使用无头 Edge、构建后的 React 和真实后台，替换 Tauri 调用桥，自动验证脱敏模拟日志、暂停恢复、去重、回城取消、提醒和两种窗口尺寸。`.\portable\campfire-core.exe --audit '完整的日志路径' | Out-String` 独立统计文件中的完整行，不连接运行中的会话，不导出内容。

在项目根目录运行 `node scripts/smoke.cjs` 可验证 portable 里的成品。脚本仅对测试子进程启用 WebView2 本地调试，使用独立的临时会话，检查回城撤销、专注模式、关窗计时、重新连接和退出后台。需要交互式 Windows 桌面。截图仅保存在被 Git 忽略的 `.tools` 下。

- 本机 TCP 仅绑定 127.0.0.1，系统分配临时端口。每次启动生成连接令牌，文件与单实例锁位于当前用户 LocalAppData 下的 Campfire/v1。会话与游戏日志摘要只存在内存，勾选另存本机。令牌文件不应共享。独立测试用 CAMPFIRE_DATA_DIR 隔离。
- 启动桌面后，命令行使用 `campfire-core.exe --status` 查看快照，用 `--send` 加 JSON 操作报点。状态会在没有任何窗口和请求时继续推进。
- 一次跟踪一个角色、一条自定义约定、一项通用手动奖励和多项地图进度。新约定替换旧约定。按「切换区域」清零同区死亡；单纯回城再进图沿用原区域。重复点击同秒死亡会合并。按「新一局」清空局内信息，保留语音、静音和模型设置。仅展示最近 60 条各类记录。
- 默认只有本地固定引导，不能解释所有自由问题。可在对话框下方输入运行中的 Ollama 本地模型名，仅自定义问题才访问本机服务。超时 45 秒；场景变化后丢弃旧回复。该版本使用 Windows 系统 curl 和 [Ollama chat 接口](https://docs.ollama.com/api/chat)，无需填写云密钥。请勿将端口转发至外部。未集成语音输入、截图、PoB 或交易服务。
- Windows 朗读只播报主动提醒，初始关闭，优先使用系统慧慧语音，找不到时尝试默认语音。手动操作会停止当前播报。后台只记录一次提醒，未启用朗读时关窗后需要重开才看到。
- 手动验收按试用说明执行。测试自动覆盖不明状态不误报、八秒边界、取消、过期、同区死亡、优先级、冷却、静音和模型上下文。数值阈值仍需真人游戏校准。

## 许可与来源

Copyright © 2026 Monokero 和篝火贡献者。原创代码以 [GNU GPL 3.0](LICENSE)（GPL-3.0-only）发布。每次发行均提供对应版本的 Git 源码标签。欢迎提交修复与体验反馈，请勿在公开 Issue 中粘贴个人日志、角色名或本机连接令牌。

篝火为非官方玩家工具，与 Grinding Gear Games、腾讯及 WeGame 无隶属关系。游戏名称、商标等权利归各自权利人。地图与任务资料参考 [PoE2DB 简中站](https://poe2db.tw/cn/)、PoE2 Wiki 等，逐项出处与交叉核对见[来源手册](docs/poe2-act1-2.md)。第三方组件遵循各自的许可，发行包内附 THIRD-PARTY-NOTICES.txt。
