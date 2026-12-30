<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>偶尔走神，也能随时跟上。</strong></p>
<p align="center">支持 Mac 和 Windows 的开源 AI 会议伴侣。边开会，边整理重点，随时回答你的问题。</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>免费下载 Mac 版</strong></a>　·
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>下载 Windows x64 版</strong></a> ·
  <a href="Desktop/README.md">使用指南</a>　·
  <a href="README.en.md">English</a>
</p>

[查看新版首页大图](docs/desktop-home.png) · [升级说明](Desktop/README.md#安装与切换) · [旧版源码与测试归档](https://github.com/Tauh8/FishMeeting/tree/deprecated/desktop-split-1.24.1)

## 会开到哪，纪要写到哪。

加入腾讯会议、飞书、Zoom 或网页课堂后，选好项目，点「开始记录」。从「当前正在聊」跟上讨论，再看「行动项」确认谁负责、什么时候交。电脑声音和麦克风分轨录制，麦克风默认关闭。

![从首页选好项目并开始记录，实时纪要跟进试用方案，列出邀请和数据看板的负责人及期限](docs/meeting-highlights.gif)

*动图使用虚构的会议和课堂内容，展示新版桌面界面。部分改动尚未包含在[当前下载版](https://github.com/Tauh8/FishMeeting/releases/latest)中。*

## 「小夏，两个方案你怎么看？」

听到你的名字，FishMeeting 会高亮刚才那句话。点「帮我回答」，助手会根据前面的讨论拟一句回复。你还可以接着问「周一看哪项数据？」

![听到小夏的名字后，点帮我回答，查看建议并追问激活率的计算方式](docs/name-alerts.gif)

还可以直接告诉助手「老师宣布下课时提醒我」。如果只是提到下课时间，点「误报，继续提醒」就能接着等。

## 老师刚才说，周五几点交？

直接问会议助手，拿到答案后点时间戳，就能回到老师说「周五晚上八点截止」的那一句。交什么、交到哪里，都能对照原话确认。

![在会议助手中询问作业截止时间，点击回答中的时间戳跳到完整转写](docs/meeting-qa.gif)

## 他说「蓝色这根」，指的是哪一个数？

在首页点「会议画面」，选中共享窗口。翻页后画面稳定下来，FishMeeting 就会自动截图。新配置默认向纪要模型发送所选窗口的截图，可在「设置 → 模型与服务 → 默认模型」关闭。使用支持图片的模型时，纪要可以把图表放在相关结论旁，保留发言里没念出来的数字。

![从会议画面捕捉激活率图表，在对应的纪要段落中查看本周 48% 和目标 60%](docs/slide-notes.gif)

## 共用一个会议账号，也能分清谁说了什么。

点击纪要里的蓝色时间戳，气泡会显示说话人和原话，同时播放这段录音。右键点击时间戳，可跳到「完整转写」并高亮原句。

在「完整转写」里点「说话人 1」填入姓名。点「应用到本场会议」，同一编号的发言会一起更新。

![回听一段录音，将说话人 1 命名为林夏，同步更新本场相关发言](docs/speaker-names.gif)

## 让下一场会议认得项目名，也认得熟悉的声音。

把人名、产品名和缩写加入项目词典。开始记录前选中项目，实时转写会优先使用对应的热词。获得对方同意后，还可以在「词典和声纹库」中切到「声纹库」，用单人录音向火山引擎[登记声纹](Desktop/README.md#火山引擎声纹)，或直接关联已有声纹 ID。下次实时转写或导入录音时，匹配到的发言会显示姓名。

![在潮汐计划的项目词典中查看转写热词，再切换到声纹库添加声纹](docs/project-voices.gif)

## 四个用途，可以共用一个模型。

新版首次打开时，可以选择「输入邀请码」「自己配置模型」或「先用本机录音」。在「默认模型」里，点「统一更换」能同时设置四个用途，也可以只给会议助手换一个模型，保留原来的纪要配置。

![首次打开时选择配置方式，查看可用服务商，为即时摘要、话题整理、会后纪要和会议助手选择模型](docs/model-setup.gif)

## 在 Windows 上安装

在 [Windows x64 发布页](https://github.com/Tauh8/FishMeeting/releases/latest) 下载 ZIP，完整解压后双击 fishmeeting.exe。

适用于 Windows 11 x64。升级前先退出旧程序，解压到新目录，首次启动会自动读取本机旧版数据。详见[桌面版使用指南](Desktop/README.md)。

## 在 Mac 上安装

适用于 Apple 芯片的 Mac，需 macOS 15 或更高版本。常规安装无需终端。

1. **下载。** 在 [FishMeeting 官方发布页](https://github.com/Tauh8/FishMeeting/releases/latest) 下载 `.dmg` 文件。安装前请结束录制并退出旧版。1.21.0 及更早的 Rust 版需手动安装本次升级。
2. **拖入。** 打开磁盘映像，将左侧的 FishMeeting 拖到右侧「应用程序」文件夹。
3. **打开。** 等待拷贝完成，推出磁盘映像，从访达的「应用程序」中双击 FishMeeting。

使用已公证的安装包时，首次启动按系统提示点「打开」。录音与会议画面的权限会在使用时申请。

<details>
<summary>旧版和本地构建提示无法验证开发者</summary>

早期版本和本地开发包未经过 Apple 公证。仅在确认下载来源且信任此版本后，关闭提示，前往「系统设置 → 隐私与安全性」，向下滚动至「安全性」。找到 FishMeeting，点「仍要打开」，按提示验证身份并点「打开」。该按钮在尝试启动后的一小时内可用。[查看 Apple 图示](https://support.apple.com/zh-cn/102445)
</details>

<details>
<summary>旧版未公证安装包提示「FishMeeting 已损坏，无法打开」</summary>

请先从官方发布页重新下载并拷贝。若提示依旧，打开「终端」，输入 `shasum -a 256` 和一个空格，将 DMG 拖入终端后回车。核对同一版本的 `SHA256SUMS`。校验不符或系统明确报告恶意软件时，请勿执行下方命令。

确认校验一致、信任此版本且应用已拷贝到「应用程序」后，可执行以下整行。命令先检查应用包的签名完整性，检查通过后仅移除 FishMeeting 的下载隔离标记。

```sh
codesign --verify --deep --strict /Applications/FishMeeting.app && xattr -d com.apple.quarantine /Applications/FishMeeting.app
```

从「应用程序」重新打开 FishMeeting。若提示 `No such xattr`，说明没有该标记。签名检查失败或仍打不开时，请[反馈问题](https://github.com/Tauh8/FishMeeting/issues)。

</details>

## 第一次使用

在「设置 → 模型与服务」中配置豆包实时转写、录音文件识别及纪要朗读。为会中快总结、慢总结、会议助手和终稿选择 DeepSeek 或其他 OpenAI 兼容服务。在 Swift 版配过的兼容服务会自动生效，无需再次输入密钥。

Mac 的会议和词典保存在 `~/FishMeeting`，声纹索引和密钥在 `~/Library/Application Support/FishMeeting`。Windows 数据保存在 `%LOCALAPPDATA%\FishMeeting`。个人 API 密钥以明文保存，请妥善保管[配置和备份](Desktop/README.md#数据与排查)。获得参会者同意后再录制。云端服务会接收相应音频、文字和你允许发送的演示画面，可能产生费用。

## 更新与构建

两端启动时及使用期间每小时检查更新。Mac 通过 Sparkle 2 校验并安装更新，可在「设置 → 通用」启用后台下载和测试版。Windows 收到提醒后，前往同一发布页下载并完整解压新版 ZIP。

在 Windows 上请按[构建指南](docs/RELEASING.md)打包。在 Apple 芯片 Mac 上安装 Xcode 命令行工具和 Rust 1.97.1 后，在仓库根目录执行以下命令。

```sh
Desktop/package.sh
open build/macos-rust/FishMeeting.app
```

[桌面源码](Desktop) · [架构与测试](docs/ARCHITECTURE.md) · [构建与发布](docs/RELEASING.md)

FishMeeting 基于 [JustSaid](https://github.com/bigbobro/JustSaid-public) 开发。保留[原始许可](LICENSE)和[第三方声明](Support/ThirdPartyNotices.txt)。
