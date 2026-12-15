<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>上课点名有提醒，开会走神能跟上，散会知道谁答应了什么。</strong></p>
<p align="center">Mac 上的开源会议助手 · 腾讯会议入会提醒 · 分说话人转写 · 实时纪要</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest">下载 Mac 版</a> ·
  <a href="#功能演示">看 39 秒演示</a> ·
  <a href="使用说明.md">使用指南</a> ·
  <a href="README.en.md">English</a>
</p>

## 刚切出去回了条消息，就轮到你发言了

> **网课上**　「林夏在吗？说说这道题的第二步。」
>
> **周会上**　「小夏，刚才那两个方案，你更倾向哪个？」

老师念全名，同事喊昵称。把两种叫法都加进[点名提醒](使用说明.md#入会和点名提醒)，开启「独立强提醒」。开始记录后，即使你正用着别的应用，转写匹配到名字时，屏幕顶部也会出现「有人叫你」。可以加一声提示音，共享屏幕时也能改成静默高亮。

**听见名字了，没听清问题？** 切回「当前正在聊」看刚才的讨论。想知道两个方案差在哪，翻一下「整理区」。「替你记」会列出讨论中提到的待办、负责人和期限。

![实时纪要演示，陈舟接下搭建看板的任务，林夏安排用户访谈，讨论要点和待办随发言更新](docs/live-minutes.gif)

[单独查看实时纪要](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/live-minutes.gif) · 14 秒加速演示 · 虚构会议

## 开会、听课时，最容易漏掉什么？

**开了十分钟，才想起没录音。** FishMeeting 检测到腾讯会议通话后会提醒你，点「开始记录」就能录，散会时再提醒你结束。麦克风默认关闭，听课、接收点名提醒都不用开麦。

**三个人共用一台电脑，到底是谁说的「我来做」？** 豆包实时转写可以区分说话人。会中右键回听原话，确认后把「说话人 2」标成「陈舟」。同一编号的发言会一起更新，生成纪要也会用这个名字，无需改腾讯会议昵称。

**老师说「这道题必考」，转写里却没有题。** 用画中画锁定腾讯会议窗口，课件翻页时自动截图，也能手动补截。散会后让支持图片的模型对照画面和转写整理纪要。项目评审里那句「按右边这版改」，也能对照当时的设计稿。[如何记录演示画面](使用说明.md#让模型结合演示画面整理纪要)

**主管要三行结论，项目组要任务清单，怎么整理？** 在「设置 → 通用」开启实验性的「会中问答」，配好模型后，在会议右栏按需要提问。

- **给主管**　「用三句话写清今天定了什么、最大风险是什么、什么事需要拍板。」
- **给项目组**　「列出任务、负责人和截止时间。没定的标出来。」
- **上网课**　「老师明确说会考哪些知识点？作业什么时候交？」

会后可生成中文或中英双语纪要。需要套用固定格式时，在「完整转写」里点「⋯ → 复制整理后全文」，把转写和格式要求一起交给自己的模型。[复制周报和复习提纲示例](使用说明.md#按自己的格式整理记录)

### 已经有模型 API，还要为会议纪要再买会员吗？

使用 FishMeeting 转写、整理纪要，无需购买腾讯会议的 AI 额度。可以在 Mac 上用 Qwen3-ASR 本地转写，也可以接入豆包。实时摘要、话题整理和会后纪要可分别选用 DeepSeek、其他服务商或自定义兼容接口。**云端服务按各自的用量和套餐计费。** [查看模型配置](使用说明.md#第一次配置)

## 功能演示

从腾讯会议入会提醒、上课点名，到实时转写、说话人认名和会后归档，一次看完。

![FishMeeting 演示，展示会议和课堂点名提醒、转写、说话人标注、画中画、纪要、项目归档和录音导入](docs/fishmeeting-demo.gif)

[单独查看完整演示](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/fishmeeting-demo.gif) · 39 秒循环播放 · 会议、课堂和人物均为虚构示例

- **漏了一段转写**　从原会议选择保留的录音，用豆包录音文件识别 2.0 补转。已有音频或视频也能[直接导入](使用说明.md#导入已有录音)。
- **想核对一个数字**　在「完整转写」里搜索关键词，点「回听」直接听那句原话。[逐句回听与补转](使用说明.md#逐句回听与补转录音)
- **想找上周定的方案**　在会议库按项目找回那场会，也可以用豆包 TTS 3.0 听纪要。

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

会议资料默认保存在 `~/FishMeeting/meetings`，密钥保存在本机钥匙串。云端识别、总结、朗读会向所选服务商发送相应音频或文字。开启「包含会议截图」时还会向纪要模型发送会议拼图。服务调用可能产生费用。请提前告知参会者并取得所需同意。点名提醒依赖转写，可能延迟或漏报。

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
