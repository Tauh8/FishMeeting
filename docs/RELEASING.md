# 生成双端版本

两个平台使用 [Desktop/Cargo.toml](../Desktop/Cargo.toml) 的版本号、同一份 Cargo.lock 和 [Desktop 工作流](../.github/workflows/desktop.yml)。公开包的 `Desktop/src/invite/profile.fm` 应为空文件。打包和签名在本地独立目录完成，私人配置和授权材料留在本机。

## 检查

在 Desktop 目录内执行以下命令。CI 在 Windows 和 macOS 原生运行器上分别执行检查和打包。

```sh
cargo fmt --check
python3 check_architecture.py
cargo test --locked --release
```

## Windows x64

安装 Rust stable、MSVC C++ 构建工具与 Windows SDK。在 PowerShell 中从仓库根目录执行以下脚本。脚本校验 ONNX Runtime 和模型，构建后重新解压 ZIP 并运行自检。输出在 `Desktop/target/dist`。

```powershell
.\Desktop\prepare.ps1
.\Desktop\package.ps1
```

## macOS arm64

在 Apple 芯片 Mac 上安装 Xcode 命令行工具、Rust 1.97.1 和 dmgbuild 2.0.0。在仓库根目录执行以下命令，确认完成应用自检、挂载校验和签名检查。构建使用 ad hoc 签名，更新清单和 DMG 使用独立的 Sparkle 签名。最后一行仅适用于持有发布密钥的维护者。

```sh
Desktop/package.sh
Desktop/dmg.sh
python3 Desktop/sign-release.py
```

## 发布顺序

1. 更新 Cargo.toml 和锁文件，在 Desktop/Info.plist 同步版本并递增构建号。更新 [发布说明](../Desktop/RELEASE.md)。合并前确认双平台测试通过。
2. 在同一提交创建并推送 `desktop-v<版本号>` 标签。标签与 Cargo 版本、Mac 版本必须一致。
3. 双端测试及安装包验证全部成功后，Actions 创建一个草稿，附上已测试的 Windows ZIP 和 SHA256SUMS-windows。
4. 在同一提交上构建并签署 Mac 版。使用 GitHub CLI 的维护者可运行 `python3 Desktop/sign-release.py --publish`，也可在草稿中添加同一目录的 DMG、SHA256SUMS 和 macos-rust.xml，核对五个附件后发布。
5. 从公开发布页下载并核对两份校验文件、ZIP、DMG 和清单，在稳定版执行 `Desktop/target/release/fishmeeting --verify-desktop-release`。确认无误后将已发布的 macos-rust.xml 原样复制到 updates/macos-rust.xml 并提交到 main。保留旧客户端已签署的静态清单。
