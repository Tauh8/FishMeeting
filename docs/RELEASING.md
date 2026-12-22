# 发布 FishMeeting for Mac

正式版使用 Rust。更新 `MacRust/Cargo.toml`、`MacRust/Cargo.lock`、`MacRust/Info.plist` 与 `MacRust/RELEASE.md`，在 Apple 芯片 Mac 上运行 `MacRust/verify-parity.sh` 和 `MacRust/package.sh`。安装 dmgbuild 2.0.0 后运行 `MacRust/dmg.sh`，校验磁盘映像并从挂载的应用运行自检。

推送形如 `macos-v1.22.0` 的版本标签后，GitHub Actions 会独立构建、测试并保存验证产物。正式更新使用本机已验证的安装包。请勿把签名私钥上传到仓库。

1. 在受信任的发布 Mac 上执行 `python3 MacRust/sign-release.py --publish`，用钥匙串签名后通过 GitHub CLI 发布。如果使用网页，去掉 `--publish`，将输出目录中的 DMG、SHA256SUMS 和 macos-rust.xml 一并上传。测试版使用 `x.y.z-beta.n` 版本号并标记为预发布。
2. 重新下载公开文件，比对 SHA256SUMS 和本地签名产物。确认一致后，把已签名的 macos-rust.xml 原样复制到 `updates/macos-rust.xml`，单独提交并推到 main。
3. 用正式包的 `Contents/MacOS/fishmeeting-rust --check-update` 验证线上清单。Windows 继续使用独立的 `windows-v*` 标签。

## Swift 版历史流程（已暂停）

保留 Swift 源码和更新清单。Rust 发布不写入旧版 Sparkle 通道。


正式版和测试版共用一个由 Sparkle 签名的清单。应用从 main 分支的 updates/appcast.xml 读取更新信息，下载对应 GitHub Release 的安装包。请保留旧版本及其附件。

## 一次性准备

在 Apple 芯片 Mac 上安装 Xcode 和 Python 3.12。首次运行 swift build 会下载固定版本的 Sparkle。发布者的 Ed25519 私钥保存在本机登录钥匙串，账户名与 CFBundleIdentifier 一致。该密钥不上传到 GitHub。请按 [Sparkle 发布指南](https://sparkle-project.org/documentation/publishing/) 安全备份并限制访问。

派生项目需修改标识符、更新地址、签名公钥和两个 Python 脚本中的仓库名称。使用自己的 generate_keys 密钥对。切勿把带有原项目更新地址的衍生版本提供给用户。

## 打包与验证

1. 从 main 的最新代码开始。修改 Support/MeetingCompanion-Info.plist 中的 CFBundleShortVersionString 和 CFBundleVersion。构建号必须高于所有历史版本。正式版用 x.y.z，测试版用 x.y.z-beta.n。
2. 执行下面的命令。测试版在 release.py 后加 --beta。脚本测试、构建、生成 Finder 磁盘映像并签名，同时检查新包与旧清单的签名。

~~~sh
python3 -m venv .build/publisher
source .build/publisher/bin/activate
python3 -m pip install dmgbuild==2.0.0
python3 Scripts/release.py
version=$(plutil -extract CFBundleShortVersionString raw Support/MeetingCompanion-Info.plist)
folder="build/releases/v$version"
python3 Scripts/verify-release.py "$folder"
~~~

独立验签脚本需要 OpenSSL 3 或更新版本。另请挂载 DMG 检查图标与打开说明，验证应用启动和设置。Apple Developer ID 签名与公证目前未配置，首次安装须保留明确提示。

## 发布顺序

提交版本改动，确认代码已推送并创建同名标签 vX.Y.Z。将下面三个附件一起上传到 GitHub Releases，可使用网页或已登录的 gh。测试版请在创建 Release 时添加 --prerelease。先检查附件可公开下载和 GitHub Actions 验签结果，再把已签名的 XML 原样复制进 main 分支。

~~~sh
gh release create "v$version" "$folder"/*.dmg "$folder"/appcast.xml "$folder"/SHA256SUMS \
  --verify-tag --title "FishMeeting $version" --notes-file release-notes.md
mkdir -p updates
cp "$folder/appcast.xml" updates/appcast.xml
git add updates/appcast.xml
git commit -m "Publish signed feed for $version"
git push origin main
~~~

请自行准备 release-notes.md，并写明 SHA-256、首次安装步骤与已知限制。不要手工整理已签名 XML、替换已经发布的 DMG、重用已发布的构建号或覆盖现有签名密钥。App 内自动更新验签失败时请发布修复版。

## Windows x64

Windows 使用单独的标签 windows-vX.Y.Z，版本来自 Windows/Cargo.toml。提交前同步更新 Windows/Cargo.lock，执行 cargo fmt --check。先在 codex/windows-release 分支上构建，确认 Windows 测试和解压后自检成功，再将同一提交合并到 main 并推送对应的版本标签。

Windows x64 工作流会在 Windows 上重新构建、测试、打包，在独立的发布任务里校验 SHA-256 和 ZIP 完整性。只有推送标签才会创建 Release。发布后更新中英文 README 的 Windows 链接。Mac 最新版链接和 Sparkle 清单保持独立。
