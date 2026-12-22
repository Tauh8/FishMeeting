> **已弃用 · 仅供查阅**　这里保留合并前的 Swift、Mac Rust 和 Windows 客户端、旧测试与构建说明。当前[统一桌面工程](https://github.com/Tauh8/FishMeeting/tree/main/Desktop)和[正式发行版](https://github.com/Tauh8/FishMeeting/releases/latest)在主线维护。

<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>偶尔走神，也能随时跟上。</strong></p>
<p align="center">支持 Mac 和 Windows 的开源 AI 会议伴侣。边开会，边整理重点，随时回答你的问题。</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>免费下载 Mac 版</strong></a>　·
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>下载 Windows x64 版</strong></a> ·
  <a href="MacRust/README.md">使用指南</a>　·
  <a href="README.en.md">English</a>
</p>

**Mac 正式版已切换到 Rust。** Swift 版暂停维护，[原版 1.19.0](https://github.com/Tauh8/FishMeeting/releases/tag/v1.19.0)、[源码](Sources)和[使用说明](使用说明.md)继续保留。Rust 版直接沿用这台 Mac 上的会议库、通用和项目词典、声纹及兼容的模型配置。首次切换请先看[安装与切换](MacRust/README.md#安装与切换)。

## 会开到哪，纪要写到哪。

加入腾讯会议、飞书、Zoom 或网页课堂时，选好项目就能开始记录。电脑声音和麦克风分轨录制，麦克风默认关闭。打开「当前正在聊」看此刻的进展，会后再看结论、讨论要点和行动项。

![讨论从上线目标转向用户访谈，会议纪要和行动项随发言更新](docs/meeting-highlights.gif)

## 「小夏，两个方案你怎么看？」

听到名字，FishMeeting 会提醒你。点「帮我回答」，结合前面的讨论准备一句回复。还可以直接跟会议助手说「老师宣布下课时提醒我」，触发后点「误报，继续提醒」即可接着等。

![点名后根据讨论准备回答](docs/name-alerts.gif)

## 老师刚才说，周五几点交？

对截止时间、数字或发言人有疑问，随时问会议助手。点时间戳跳回原话，在完整转写里逐句回听。

![会议助手从发言中找到周五晚八点的提交要求](docs/meeting-qa.gif)

## 看得见，才记得全。

选中会议或演示窗口，画面稳定翻页时自动截图。开启图片发送并配置支持图片的模型后，助手会结合发言挑选有用的图表，把它放进对应段落。

![共享画面中的目标数字补充了会议纪要](docs/slide-notes.gif)

## 每一句话，都有名有姓。

同一个会议账号里有三个人说话？给「说话人 1」指定姓名，同一编号的发言会一起更新。获得对方同意后，可以登记本地声纹。把人名、产品名和缩写加入项目词典，实时转写和录音导入都会使用。

![回听并为说话人指定姓名](docs/speaker-names.gif)

演示使用虚构内容和早期版本界面。当前操作请参见 [Mac 使用指南](MacRust/README.md)。

## 在 Windows 上安装

在 [Windows x64 发布页](https://github.com/Tauh8/FishMeeting/releases/latest) 下载 ZIP，完整解压后双击 fishmeeting.exe。声纹模型和运行库随包提供，请保留在程序旁边。

适用于 Windows 11 x64。首次使用请先配置豆包语音与大模型。Windows 版的界面和功能与上方 Mac 演示有差异，详见 [Windows 使用指南](Windows/README.md)。

## 在 Mac 上安装

适用于 Apple 芯片的 Mac，需 macOS 15 或更高版本。常规安装无需终端。

1. **下载。** 在 [FishMeeting 官方发布页](https://github.com/Tauh8/FishMeeting/releases/latest) 下载 `.dmg` 文件。安装前请结束录制并退出旧版。1.21.0 及更早的 Rust 版需手动安装本次升级。
2. **拖入。** 打开磁盘映像，将左侧的 FishMeeting 拖到右侧「应用程序」文件夹。
3. **打开。** 等待拷贝完成，推出磁盘映像，从访达的「应用程序」中双击 FishMeeting。

**如果提示无法验证开发者**

本版未使用 Apple Developer ID 签名，未经 Apple 公证。仅在确认下载来源且信任此版本后，关闭提示，前往「系统设置 → 隐私与安全性」，向下滚动至「安全性」。找到 FishMeeting，点「仍要打开」，按提示验证身份并点「打开」。该按钮在尝试启动后的一小时内可用。[查看 Apple 图示](https://support.apple.com/zh-cn/102445)

<details>
<summary>如果提示「FishMeeting 已损坏，无法打开」</summary>

请先从官方发布页重新下载并拷贝。若提示依旧，打开「终端」，输入 `shasum -a 256` 和一个空格，将 DMG 拖入终端后回车。核对同一版本的 `SHA256SUMS`。校验不符或系统明确报告恶意软件时，请勿执行下方命令。

确认校验一致、信任此版本且应用已拷贝到「应用程序」后，可执行以下整行。命令先检查应用包的签名完整性，检查通过后仅移除 FishMeeting 的下载隔离标记。

```sh
codesign --verify --deep --strict /Applications/FishMeeting.app && xattr -d com.apple.quarantine /Applications/FishMeeting.app
```

从「应用程序」重新打开 FishMeeting。若提示 `No such xattr`，说明没有该标记。签名检查失败或仍打不开时，请[反馈问题](https://github.com/Tauh8/FishMeeting/issues)。

</details>

## 第一次使用

在「设置 → 模型与服务」中配置豆包实时转写、录音文件识别及纪要朗读。为会中快总结、慢总结、会议助手和终稿选择 DeepSeek 或其他 OpenAI 兼容服务。在 Swift 版配过的兼容服务会自动生效，无需再次输入密钥。

会议和词典保存在 `~/FishMeeting`，声纹和明文密钥保存在 `~/Library/Application Support/FishMeeting`。请妥善保管凭据文件和[旧配置备份](MacRust/README.md#数据与排查)。获得参会者同意后再录制。云端服务会接收相应音频、文字和你允许发送的演示画面，可能产生费用。

## 更新与构建

Rust 版通过 Sparkle 2 检查 GitHub Releases，启动时和使用期间每小时检查更新。在「设置 → 通用」可启用后台下载、接收测试版或手动检查更新。Swift 版保持原更新通道。

安装 Xcode 命令行工具和 Rust 1.97.1 后，在仓库根目录执行以下命令。

```sh
MacRust/package.sh
open build/macos-rust/FishMeeting.app
```

[后端对照记录](MacRust/PARITY.md) · [构建与发布](docs/RELEASING.md) · [Windows 源码](Windows)

FishMeeting 基于 [JustSaid](https://github.com/bigbobro/JustSaid-public) 开发。保留[原始许可](LICENSE)和[第三方声明](Support/ThirdPartyNotices.txt)。
