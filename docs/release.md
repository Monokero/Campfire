# 篝火发布指南

## 在另一台电脑上使用

打开 [最新正式版](https://github.com/Monokero/Campfire/releases/latest)，下载 [Campfire-windows-x64.zip](https://github.com/Monokero/Campfire/releases/latest/download/Campfire-windows-x64.zip)，完整解压到当前用户可写的文件夹，双击 `campfire.exe`。保留同目录的 `campfire-core.exe`。玩家无需 Git、GitHub 账号或发布工具。

0.4.0 是首个支持检查更新的版本。旧版用户需先完全退出篝火，再安装一次新版。后续只有正式发布的版本会送达。篝火启动时和后台运行期间每隔约 3 分钟检查一次。新版校验通过后，选择「更新并重启」并确认才会结束本局、替换文件。网络中断时可继续用已有版本。更换电脑不会同步地图勾选、游戏日志或对话。

篝火采用 GPL-3.0-only。每个正式版均可通过 `https://github.com/Monokero/Campfire/tree/v{version}` 获取该版本的完整源码、锁文件和构建脚本。例如 [v0.4.0 对应源码](https://github.com/Monokero/Campfire/tree/v0.4.0)。ZIP 内含 `LICENSE` 和 `THIRD-PARTY-NOTICES.txt`。第三方声明列出对应版本的源码地址、依赖来源与许可文本。

## 维护者如何发布

使用公开仓库的完整克隆。开发环境见 [README](../README.md)。发布端还需要 Windows x64、PowerShell 7.2 或更高版本、Git、已登录并能管理此仓库的 GitHub CLI，以及 Windows 当前用户下的发布签名密钥。普通开发者无需发布密钥即可通过 `scripts/build.ps1` 构建和测试。

1. 递增稳定版本号，例如从 `0.4.0` 到 `0.4.1`。同步 `Cargo.toml`、`Cargo.lock`、`package.json`、`package-lock.json`、`src-tauri/tauri.conf.json` 和版本说明。
2. 确认作者和提交者使用 GitHub noreply 邮箱。检查公开内容中没有私人日志、账号、路径或凭据。提交已审查的变更并推送到公开仓库的 `main`，确认 [Windows CI](https://github.com/Monokero/Campfire/actions/workflows/ci.yml) 通过。
3. 确保本地 `main` 与公开分支一致且工作区干净。在项目根目录运行以下命令。

```powershell
pwsh -NoProfile -File scripts/publish-release.ps1
```

此命令会调用现有构建脚本，检查版本，打包，使用本机密钥签名，再向 GitHub 推送该提交的单个轻量标签。脚本使用 [GitHub CLI 创建草稿](https://cli.github.com/manual/gh_release_create)，核对两个附件各自的 [SHA-256 摘要](https://docs.github.com/en/rest/releases/releases#get-a-release)后[公开并设为最新版](https://cli.github.com/manual/gh_release_edit)。它不会推送分支、历史标签或覆盖同名版本。

若已单独构建并确认二进制与当前提交一致，可加 `-SkipBuild` 复用 Cargo 的 `target/release`。从其他目录读取二进制时加 `-SkipBuild -BinDir <目录>`。这两个参数也适用于下方本机打包命令。跳过构建时仍需保留锁定的 Windows Cargo 依赖缓存和 `node_modules`，用于离线生成声明。版本检查不能替代构建来源检查。

本地预览只生成 `release/Campfire/` 和 `release/Campfire.zip`，不使用正式版签名或发布渠道。预览号不可用于正式版打包。开发历史查 Git 提交，正式发布历史查 GitHub 标签与 Release。

## 在本机检查签名包

只需在发布电脑上运行打包脚本即可生成签名产物，不会创建标签或访问 GitHub Releases。

```powershell
pwsh -NoProfile -File scripts/package-release.ps1
```

输出目录为 `release/`。

| 文件 | 内容 |
|---|---|
| `Campfire-windows-x64.zip` | 根目录仅包含 `campfire.exe`、`campfire-core.exe`、`START.txt`、`poe2-act1-2.md`、`LICENSE`、`THIRD-PARTY-NOTICES.txt` |
| `latest.json` | 稳定版本号 `version`、压缩包小写十六进制 `sha256`、字节数 `size` 和 Base64 编码的 `signature` |

签名使用 Windows 用户密钥库中的不可导出密钥 `Campfire.Release.Monokero.v1`。公钥以 Base64 编码的 EccPublicBlob 存在 `crates/core/src/update-public.txt`。脚本检查公钥匹配后，用 ECDSA P-256 和 SHA-256 生成 64 字节 IEEE P1363 签名并自检。待签名文本使用无 BOM 的 UTF-8，每行末尾为 LF，最后一行也保留 LF。

```text
Campfire-windows-x64
{version}
{sha256}
{size}
```

签名用于验证更新来源和包内容。Windows 可执行文件的 Authenticode 代码签名另行处理。CI 只构建和测试。切勿上传签名私钥，也不要将其写入仓库、工作流或更新包。若原密钥丢失，已安装版本无法信任新密钥，需要玩家手动安装包含新公钥的可信版本。

## 发布中断时

遇到同名标签、已有草稿或附件摘要不匹配，脚本会停止。先在 GitHub 检查标签指向、草稿状态和附件摘要。只有标签指向已审核的提交且两个附件与本地签名产物完全一致时，才可手动公开该草稿。若内容已变更或旧版本已公开，递增版本重新构建并发布。保留旧版标签和源码，便于使用者回查。
