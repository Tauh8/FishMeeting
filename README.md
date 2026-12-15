<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center">为 Mac 设计的会议伴侣，从实时转写到项目归档。</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest">下载最新版</a> ·
  <a href="使用说明.md">使用指南</a> ·
  <a href="docs/RELEASING.md">版本发布</a> ·
  <a href="README.en.md">English</a>
</p>

## 开会、上网课，两个容易错过的时刻

**刚进腾讯会议，忘了点录音？** FishMeeting 检测到通话后，会在屏幕顶部提醒你。点「开始记录」就能跟上，也可以直接忽略。散会时再提醒你结束记录。

**同事喊「小夏」，老师点「林夏」？** 把名字和昵称都加进「点名提醒」。记录时，电脑声音里有人叫到你，可以在界面里静默高亮，也可以在 FishMeeting 退到后台时，让屏幕顶部弹出「有人叫你」，再配一声提示音。

[设置入会和点名提醒](使用说明.md#入会和点名提醒) · 豆包实时转写用户请升级到 **1.17.1** 或更新版本。

## 功能演示

![FishMeeting 的腾讯会议入会和散会提醒、工作会议和网课点名提醒、实时转写、说话人命名、画中画截图、纪要与待办、项目归档和录音导入](docs/fishmeeting-demo.gif)

[单独查看动图](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/fishmeeting-demo.gif) · 39 秒循环播放 · 会议、课堂和人物均为虚构示例

- **会中记录**　默认只录电脑声音，需要发言时再开麦。豆包流式语音识别 2.0 自动区分说话人，右键一句话即可回听、给发言人命名。
- **保存演示画面**　画中画锁定腾讯会议等应用的单个窗口，翻页等明显变化会触发截图，也可以手动补截。
- **整理纪要和待办**　用自己的 DeepSeek 等模型提炼结论、负责人和期限。纪要沿用指定的姓名，支持豆包 TTS 3.0 朗读。
- **按项目找回会议**　在会议库新建项目，把相关会议归到一起，按项目筛选或搜索原话。
- **导入录音**　把已有音频或视频拖进应用，选豆包录音文件识别或按原速流式转写。实时会议直接用会中转写生成纪要。

## 在 Mac 上安装

需要 Apple 芯片和 macOS 15 或更高版本。旧版用户请先退出应用，手动安装一次带更新器的版本。

1. 在 [GitHub Releases](https://github.com/Tauh8/FishMeeting/releases/latest) 下载 DMG 和同一版本的 SHA256SUMS。将两份文件放在同一文件夹，在该文件夹的终端运行 `shasum -a 256 -c SHA256SUMS`。请确认文件名正确、结果为 OK，且来源可信。
2. 打开 DMG，将 FishMeeting 拖进「应用程序」，等拷贝完成后推出磁盘映像。
3. 本版没有 Apple Developer ID 签名和公证。如果 macOS 阻止打开，确认来源后可按 [Apple 的说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac) 在「系统设置 → 隐私与安全性」中选择「仍要打开」。

如果选择终端方式，**仅在完成校验和拷贝后、首次打开前**执行以下命令。它会移除这一个应用的下载隔离标记。磁盘内的「安装说明.txt」也可复制命令。来源不明、校验失败或系统报告恶意软件时，请停止安装。

```sh
xattr -d com.apple.quarantine "/Applications/FishMeeting.app"
```

<img src="docs/installation.png" width="760" alt="安装窗口，左侧应用拖至右侧应用程序文件夹，下方附首次打开说明">

## 第一次使用

按 ⌘, 打开「设置 → 模型与服务」。在实时转写、录音导入和纪要朗读页分别查看开通入口，按需启用火山引擎服务。然后添加语言模型服务商，填入自己的密钥，获取模型列表并选择默认模型。[详细步骤](使用说明.md)

会议资料默认保存在 `~/FishMeeting/meetings`，密钥保存在本机钥匙串。云端识别、总结、朗读会向所选服务商发送相应音频或文字，可能产生费用。请提前告知参会者并取得所需同意。

## 自动更新

「设置 → 通用 → 应用更新」中可以手动检查，或让 FishMeeting 在启动时和使用期间每小时检查。发现新版会在右下角提示，不抢占当前窗口。可立即更新、明天提醒、取消下载或退出时安装。后台下载和测试版默认关闭。

<img src="docs/update-panel.png" width="366" alt="右下角的更新提醒，提供明天提醒、退出时安装和立即更新三个操作">

[更新清单](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/updates/appcast.xml) 和 GitHub Releases 的 DMG 由 Sparkle 2 验证 Ed25519 签名。首次手动安装请按上面的步骤核对文件。

## 从源码运行

使用带 Swift 6.3 的 Xcode，首次构建需要联网下载依赖。调试构建不会启动正式版更新器。

```sh
swift test -j 6
Scripts/package-companion.sh debug
open build/FishMeeting-调试.app
```

FishMeeting 基于 [JustSaid](https://github.com/bigbobro/JustSaid-public) 开发。保留[原始许可](LICENSE)和[第三方声明](Support/ThirdPartyNotices.txt)。上游语音 SDK 的下载地址和校验值记录在 [NativeSpeech](Dependencies/NativeSpeech) 中。
