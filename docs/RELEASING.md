# 生成双端版本

两个平台使用 [Desktop/Cargo.toml](../Desktop/Cargo.toml) 的版本号、同一份 Cargo.lock 和 [Desktop 工作流](../.github/workflows/desktop.yml)。公开包的 `Desktop/src/invite/profile.fm` 应为空文件。正式包在 GitHub 托管的独立运行器上签名。私人模型配置、证书、密码和更新密钥不可提交到仓库。

## 检查

在 Desktop 目录内执行以下命令。CI 在 Windows 和 macOS 原生运行器上分别执行检查和打包。

```sh
cargo fmt --check
python3 check_architecture.py
cargo test --locked --release
```

## Windows x64

安装 Rust stable、MSVC C++ 构建工具与 Windows SDK。在 PowerShell 中从仓库根目录执行以下脚本。脚本构建可执行文件，打包后重新解压 ZIP 并运行自检。输出在 `Desktop/target/dist`。

```powershell
.\Desktop\prepare.ps1
.\Desktop\package.ps1
```

## macOS arm64

### 首次配置

仅需在持有原有 Sparkle 更新密钥的维护者 Mac 上配置一次。先在 GitHub 保护 `main` 和 `desktop-v*` 标签，限制能修改发布工作流和创建发布标签的账号。建议给 `macos-release` 添加部署审批人。

1. 在 Xcode 的「Settings → Accounts → Manage Certificates」创建或选择 [Developer ID Application](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/)。确认证书与私钥已配对并位于登录钥匙串。如果需要手动选择，可在「钥匙串访问 → 我的证书」导出加密的 .p12，保存在仓库外。Apple Development 证书不能用于分发。
2. 在 [Apple 账户](https://account.apple.com/) 的「登录与安全性 → App 专用密码」生成用于公证的[专用密码](https://support.apple.com/zh-cn/102654)。
3. 安装 GitHub CLI，双击 [setup-macos-release.command](../Desktop/setup-macos-release.command) 或从仓库根目录运行 `./Desktop/setup-macos-release.command`。助手会引导登录 GitHub、检查管理员权限并请求确认。检测到唯一有效的 Developer ID Application 时，输入 1 可在内存中将这张证书和配对私钥打包为加密的 .p12，密码由助手随机生成。输入 2 或未检测到唯一签名身份时，可拖入手动导出的 .p12 并输入导出密码。允许 Sparkle 读取原有密钥后，助手校验公钥并把六项凭据写入 `Tauh8/FishMeeting` 的 [macos-release 环境](https://github.com/Tauh8/FishMeeting/settings/environments)。重新运行会覆盖同名机密。
4. 助手最后可启动验证。也可在 [Desktop → Run workflow](https://github.com/Tauh8/FishMeeting/actions/workflows/desktop.yml) 选择 `main` 并勾选签名测试。测试会向 Apple 提交当前主分支的应用和 DMG，实际签名、装订、挂载、自检，并验证 Sparkle。签名产物 `macos-signed` 仅含 DMG 和校验文件，不生成发布草稿，不修改在线更新清单。普通分支、PR 和未勾选测试的手动运行只做常规构建。

如需手动配置，在 GitHub 的 Settings → Environments 创建 `macos-release`，选择 Selected branches and tags，分别添加分支 `main` 和标签 `desktop-v*`。设置以下 Environment secrets，保持原有客户端的更新密钥。助手遇到其他部署范围会停止，不会更改已有审批规则。

| 机密 | 内容 |
| --- | --- |
| `APPLE_TEAM_ID` | 证书中的 10 位团队 ID |
| `MACOS_CERTIFICATE_P12` | 加密 .p12 的单行 Base64 |
| `MACOS_CERTIFICATE_PASSWORD` | 导出证书时设置的密码 |
| `APPLE_ID` | 开发者账号邮箱 |
| `APPLE_APP_PASSWORD` | Apple App 专用密码 |
| `SPARKLE_PRIVATE_KEY` | 现有 Sparkle 更新私钥，必须与 `Info.plist` 的 `SUPublicEDKey` 匹配 |

### 本地预览

在 Apple 芯片 Mac 上安装 Xcode 命令行工具、Rust 1.97.1、Python 3.12 和 dmgbuild 2.0.0。从仓库根目录运行以下命令。预览包使用临时签名，不能作为正式版发布。测试使用一次性密钥，不需要访问正式证书。

```sh
Desktop/package.sh
Desktop/dmg.sh
python3 -m unittest discover -s Desktop/tests -p 'test_macos*.py'
```

## 发布顺序

1. 更新 Cargo.toml、Cargo.lock 和 Desktop/Info.plist 中的版本，递增 `CFBundleVersion`，同步 [发布说明](../Desktop/RELEASE.md) 的版本与文件名。将变更合入 main。
2. 在已合并的提交上创建并推送 `desktop-v<版本号>` 标签。Windows 和 macOS 都完成测试后，签名任务在独立运行器上对 Sparkle 和主程序从内向外签名，启用强化运行时和时间戳。应用通过自检、公证及票据装订后才会打包。
3. DMG 单独签名、公证及装订。通过 Gatekeeper 评估、挂载和应用自检后计算 SHA-256，使用原有 Sparkle 密钥签署最终 DMG 和更新清单。公证失败可在 Actions 中查看提交 ID 和 Apple 返回的日志，失败不会改用临时签名发布。
4. Actions 将两个平台放入同一份草稿。核对 DMG、Windows ZIP、`SHA256SUMS`、`SHA256SUMS-windows` 和 `macos-rust.xml` 五个附件，手动发布。工作流不会覆盖已公开的版本。
5. 从公开发布页下载并核对两份校验文件、ZIP、DMG 和清单，在稳定版执行 `Desktop/target/release/fishmeeting --verify-desktop-release`。确认无误后将已发布的 `macos-rust.xml` 原样复制到 `updates/macos-rust.xml` 并提交到 main。保留旧客户端已签署的静态清单。
