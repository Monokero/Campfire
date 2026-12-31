# BD 顾问与 PoB2 本机试算

手写路线、导入快照及贴屏无需安装计算器。打开「设置与工具 → BD 顾问」即可操作。点击右上「管理 BD」可单独安装或移除计算器，清空当前角色的 BD 数据。

## 路线与快照

- 每个已确认角色可保留 8 份路线，每份最多 6 个阶段。路线可编辑、解绑、删除或通过文本模板复用。模板包含自写链接和笔记，共享前请核对。阶段完成数由玩家自己确认，换装试算不会修改角色、天赋或地图进度。
- 「想抄的」保存目标，「正在用的」保存本人快照。粘贴 PoB2 压缩码或 XML。只在本机解析，不抓取链接。默认临时保留 15 分钟，切换角色、话题或退出后台即清除。选择保存在本机后，使用 Windows 当前用户的 DPAPI 按角色独立加密。导入新快照会清除旧试算。
- 角色身份未确认时只能临时导入和试算。计算时明确选择基线。实际装备、技能、手动填写的目标和游戏中后来发生的变动不会自动同步。
- 贴屏只取本次摘要。点「用于提问」后，图文顾问凭本机一次性凭据接收精简草稿。路线可含已确认或手填的当前等级、目标等级、阶段和属性。试算可含快照等级、模拟敌人等级、换装数值和限制。角色名、装备名、链接、笔记和 PoB 原文不会自动带入。可删改等级等文字，预览后点「确认发送一次」才会发给 DeepSeek。

## 可选计算器

固定使用 [Path of Building Community for PoE2 v0.28.0](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/releases/tag/v0.28.0) 的树版本 `1_0`，构筑格式 `0_1`。主代码© 2016 David Gowor，MIT 许可。游戏数据等权利归 Grinding Gear Games，组件以[上游许可](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/v0.28.0/LICENSE.md)为准。篝火仓库与安装包不内置 PoB 的程序、脚本、图片或数据包。首次确认后从上游获取，安装目录保留完整许可。

在线安装下载约 473 MiB，建议预留 600 MiB 空间。安装后 41,692,892 字节，约 39.76 MiB。安装路径为 `%LOCALAPPDATA%\Campfire\v1\bd-pob2-0.28.0`。计算时临时启动一个无图形界面的子进程，限制单进程、最多 35 秒、1280 MiB 私有提交量，结束立刻退出。Windows Job 负责资源边界，未使用虚拟机隔离。

离线安装时，在 `%LOCALAPPDATA%\Campfire\v1\bd-offline` 放入下列 3 个对应名称的文件。有该目录即采用离线模式，缺件或摘要不符会拒绝安装。移除计算器时保留自行准备的离线文件。回到在线安装可将该目录移开。

| 本机文件 | 来源 | 字节 |
|---|---|---:|
| portable.zip | [固定发行包](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/releases/download/v0.28.0/PathOfBuildingCommunity-PoE2-Portable.zip) | 495,745,946 |
| HeadlessWrapper.lua | [同版本无界面入口](https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/e149e23ace8f0af29a50b385d0703c28b3b74701/src/HeadlessWrapper.lua) | 2,494 |
| _SimpleGraphic.def.lua | [同版本图形接口定义](https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/e149e23ace8f0af29a50b385d0703c28b3b74701/src/_SimpleGraphic.def.lua) | 13,495 |

[发行包 SHA-256](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/releases/expanded_assets/v0.28.0) 与本应用固定摘要一致。两个源文件固定到同一提交，摘要由本机核对。来源和输出各文件的完整 SHA-256 见 [runtime.rs](runtime.rs)。每次启动前重新核验计算模块。安装只提取固定名单内容，不运行下载包内的 EXE。计算器不读取已有 PoB 配置、账户、剪贴板或游戏内存。

## 如何理解结果

| 输入 | 可用范围 |
|---|---|
| 国服装备文本 | 固定数值的稀有红玉、蓝玉、黄玉、紫晶、青金、锻铁戒指，或铁锻、粗制、青铜、坚石胫甲。保留等级、基底、固有词缀、品质和防御数据 |
| 另一快照同槽 | 支持上述受限戒指，以及部分英文固定词缀的稀有鞋、手套、头盔、胸甲、腰带和项链。只替换选中槽位，沿用基线的技能、装备组、天赋和敌人条件 |
| 临时无法核算 | 武器、盾、特殊底材、插槽、未识别词缀、带浮动范围的候选、自定义修正和不符的条件。条件不完整时只预览，或在试算时具体告知 |

- 仅展示 PoB 给出的读数。表中的横线表示未取到可靠数值。试算按「基线 → 同槽换装 → 还原复算」顺序执行。复原读数不一致、基线条件变化或装备实际未生效都会停算。
- 主技能直击 DPS 对应 TotalDPS，综合 DPS 对应 CombinedDPS。有效生命依赖模拟敌人的伤害组成。请另核单次承伤、触发频率、实战覆盖率和国服当前版本。
- 对地狱阔步（火闪打），单次自伤与可用生命仅作风险提示。还要核对奉献之焰、球数、技能使用频率、护盾及实际承伤与回复。双持请核对所选武器组及技能用手。
- 当前版本对「欧罗的贡品」只有一项受限例外。激活组固定长剑的两行未支持词缀须逐字匹配，随结果标明「不计嵌珠和自动得球，不能代表实战续航」。其他不识别的装备词缀会停止试算。

## 工程复验

在 Windows 工作树内使用项目原有工具链，运行 `cargo test --offline --locked -p campfire-core builds::`、`cargo build --offline --locked -p campfire-core` 和 `npm run build`。再运行 `node scripts/builds-workbench.cjs target/debug`，用无头 Edge 和隔离后台测试合成角色切换、贴屏、导入与取消，并用本机模拟服务验证草稿须确认才发送。运行 `node scripts/owner-tools-smoke.cjs target/debug` 核对旧档迁移、跨角色隔离、凭据失效和删除重试。

有独立的合成核对样本时，可运行 `node scripts/builds-engine.cjs target/debug <样本目录> <证据目录>`。此脚本使用专用的虚构 85 级地狱阔步样本及固定断言，需准备 build.xml、同一份 build.code、仅换戒指的 resist.xml 和上游文件 portable.zip、wrapper.lua、runtime/_SimpleGraphic.def.lua。加 `--online` 才下载上游资源。请勿使用玩家导出数据。核对样本和第三方文件不随应用分发。
