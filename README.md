<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center">Mac 上的 AI 会议伴侣，边开会，边整理纪要。</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest">下载最新版</a> ·
  <a href="#功能演示">完整演示</a> ·
  <a href="使用说明.md">使用指南</a> ·
  <a href="README.en.md">English</a>
</p>

## 主要功能

- **自动检测腾讯会议，一键开始录制**　入会后点「开始记录」，散会时提醒你停止。麦克风默认关闭。
- **分说话人实时转写**　豆包自动区分发言人。右键回听原话、指定姓名，纪要沿用你标注的名字。
- **实时纪要**　「当前正在聊」概括讨论，「整理区」按话题梳理结论，「替你记」列出待办、负责人和期限。

![实时纪要演示：陈舟接下搭建看板的任务，林夏安排用户访谈，讨论要点和待办随发言更新](docs/live-minutes.gif)

[单独查看实时纪要](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/live-minutes.gif) · 14 秒加速演示 · 使用虚构会议内容

## 功能演示

**开会、上课时的点名提醒**　把名字和昵称都加进「点名提醒」。记录时，同事喊「小夏」或老师点「林夏」，FishMeeting 可以静默高亮，也可以在后台弹出「有人叫你」并播放提示音。

[设置入会和点名提醒](使用说明.md#入会和点名提醒) · 豆包实时转写用户请升级到 **1.17.1** 或更新版本。

![FishMeeting 的腾讯会议入会和散会提醒、工作会议和网课点名提醒、实时转写、说话人命名、画中画截图、纪要与待办、项目归档和录音导入](docs/fishmeeting-demo.gif)

[单独查看动图](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/fishmeeting-demo.gif) · 39 秒循环播放 · 会议、课堂和人物均为虚构示例

- **结合演示画面生成纪要**　画中画锁定腾讯会议等应用的单个窗口，翻页时自动截图，也可手动补截。有可用截图时，「包含会议截图」默认开启。确认生成后，支持图片的模型会结合演示画面和转写整理纪要。关闭开关可只发送文字。
- **生成和朗读会后纪要**　用自己的 DeepSeek 等模型整理正式纪要，按需用豆包 TTS 3.0 朗读。
- **按项目找回会议**　在会议库新建项目，把相关会议归到一起，按项目筛选或搜索原话。
- **逐句回听与补转**　在「完整转写」点发言旁的「回听」，也可右键回听段落中的一句。漏转时，选本场保留的电脑声音或麦克风录音，用豆包录音文件识别 2.0 补转到原会议。[操作说明](使用说明.md#逐句回听与补转录音)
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

## 第一次使用

按 ⌘, 打开「设置 → 模型与服务」。在实时转写、录音导入和纪要朗读页分别查看开通入口，按需启用豆包流式语音识别 2.0 等火山引擎服务。然后添加语言模型服务商，填入自己的密钥，获取模型列表并选择默认模型。[详细步骤](使用说明.md)

会议资料默认保存在 `~/FishMeeting/meetings`，密钥保存在本机钥匙串。云端识别、总结、朗读会向所选服务商发送相应音频或文字。开启「包含会议截图」时还会向纪要模型发送会议拼图。服务调用可能产生费用。请提前告知参会者并取得所需同意。

## 自动更新

「设置 → 通用 → 应用更新」中可以手动检查，或让 FishMeeting 在启动时和使用期间每小时检查。发现新版会在右下角提示，不抢占当前窗口。可立即更新、明天提醒、取消下载或退出时安装。后台下载和测试版默认关闭。

[更新清单](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/updates/appcast.xml) 和 GitHub Releases 的 DMG 由 Sparkle 2 验证 Ed25519 签名。首次手动安装请按上面的步骤核对文件。

## 从源码运行

使用带 Swift 6.3 的 Xcode，首次构建需要联网下载依赖。调试构建不会启动正式版更新器。[版本发布指南](docs/RELEASING.md)

```sh
swift test -j 6
Scripts/package-companion.sh debug
open build/FishMeeting-调试.app
```

FishMeeting 基于 [JustSaid](https://github.com/bigbobro/JustSaid-public) 开发。保留[原始许可](LICENSE)和[第三方声明](Support/ThirdPartyNotices.txt)。上游语音 SDK 的下载地址和校验值记录在 [NativeSpeech](Dependencies/NativeSpeech) 中。
