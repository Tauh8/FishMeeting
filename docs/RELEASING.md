# 发布 FishMeeting

## macOS 和 Windows 共用一个 Release

1. 同步两端 Cargo.toml、Cargo.lock、MacRust/Info.plist 的版本号，递增 CFBundleVersion。更新 MacRust/RELEASE.md。在 codex/windows-release 分支验证 Windows 构建。
2. 在 Apple 芯片 Mac 上运行 `MacRust/verify-parity.sh`、`MacRust/package.sh` 和 `MacRust/dmg.sh`。将通过验证的提交推到 main，创建一个 `desktop-vX.Y.Z` 标签并推送。两端的 GitHub Actions 都监听这个标签。
3. Windows 任务重新编译、测试并解压自检。校验通过后，工作流在 GitHub 上创建草稿并上传 ZIP 和 SHA256SUMS-windows。Mac 云端任务只验证构建，本地保留签名私钥。
4. 两端通过后，在发布 Mac 上运行 `python3 MacRust/sign-release.py --publish`。脚本检查草稿和 Windows 附件，签名并上传 DMG、SHA256SUMS、macos-rust.xml，最后发布同一份 Release。也可省略 --publish 并将这三个文件上传至已有草稿再发布。测试版使用 X.Y.Z-beta.n 并标记为预发布。
5. 重新下载两端安装包和清单，核对 SHA-256 及 Sparkle 签名。确认一致后把签名的 macos-rust.xml 原样复制到 `updates/macos-rust.xml`，单独提交并推到 main。用正式包的 `Contents/MacOS/fishmeeting-rust --check-update` 验证线上清单。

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
