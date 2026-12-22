<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>偶尔走神，也能随时跟上。</strong></p>
<p align="center">支持 Mac 和 Windows 的开源 AI 会议伴侣。边开会，边整理重点，随时回答你的问题。</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>免费下载 Mac 版</strong></a>　·　
  <a href="https://github.com/Tauh8/FishMeeting/releases/tag/windows-v1.20.0"><strong>下载 Windows x64 版</strong></a> ·
  <a href="使用说明.md">使用指南</a>　·　
  <a href="README.en.md">English</a>
</p>

## 会开到哪，纪要写到哪。

讨论还在继续，重点已经清晰。

刚才聊到了哪一步？哪些事已经定了？打开「当前正在聊」看进展，回到「整理区」看结论。说好的分工和截止时间，都在「替你记」里。

![实时纪要从当前话题切到讨论要点，再把林夏周末要做的五场访谈记为待办](docs/meeting-highlights.gif)

## 「小夏，两个方案你怎么看？」

刚切去回了条消息，就听见自己的名字。

**先提醒，再帮你接上话。** FishMeeting 从转写里发现有人叫你，马上提醒。等对方说完，会议助手会简短回顾大家在讨论什么，给你一句可以参考的回答。点「继续追问」，刚才的发言和建议会一起带过来。

![同事点名小夏，会议助手给出先邀请 200 人试用的建议。点击继续追问，确认周一要看激活率。](docs/name-alerts.gif)

在[点名提醒](使用说明.md#有人叫我时如何快速接上话)里填好名字和昵称，选择「背景与建议」即可启用。默认仅提醒。助手不会替你开麦或发言。

## 老师刚才说，周五几点交？

课还在上，不用打断老师。按 **⌘J** 问会议助手「这周的作业怎么交？」再追问「报告里要注意什么？」点答案下的时间，回到老师说的那一句。

![会议助手从课堂转写里找出周五晚八点前提交一页报告的要求，再定位到老师提醒隐去受访者姓名的原话。](docs/meeting-qa.gif)

开会时也可以右键一句发言，问「这个决定和上次有什么不同？」按需选取会议截图或同项目的往期纪要。散会后，在会议库接着问，把回答存为笔记或待办。[了解会议助手](使用说明.md#会议助手)

## 看得见，才记得全。

「这张表的数据需要调整。」　「选右边这个方案。」　「这道题是考试重点。」

有些信息，藏在声音之外。

点「自动截屏」选中会议、浏览器网课或演示窗口。PPT 翻页、文档画面明显变化时，FishMeeting 在后台截图。点纪要里的「截图」就能按时间回看。结束后，选择支持图片的模型，让它[对照画面和转写整理纪要](使用说明.md#让模型结合演示画面整理纪要)。

![自动截取两页演示文稿，生成纪要时包含会议截图，纪要中列出幻灯片里的激活率目标和人数](docs/slide-notes.gif)

## 每一句话，都有名有姓。

三个人共用一个会议账号，也能分清是谁说了「我来做」。

豆包实时转写可以区分发言人。会中右键回听一句原话，把「说话人 1」改成「林夏」。同一编号的发言会一起更新，之后生成的纪要也会用这个名字。

![右键重放发言，为说话人 1 指定姓名，同一人的其他发言同步显示为林夏](docs/speaker-names.gif)

## 打开会议，剩下的就简单了。

加入腾讯会议、飞书、Zoom 或打开网页课堂，FishMeeting 会根据声音活动和窗口特征提醒你开始记录。即使没开麦，也能识别匹配的会议和网课。选项目、确认截屏，点一次就开录。

没来得及取名？生成纪要时，AI 会根据讨论内容给未命名的会议起个标题，方便下次找回。

无需邀请机器人入会。麦克风默认关闭，需要时再打开。[设置入会提醒](使用说明.md#会议和网课检测)

![检测到腾讯会议通话后点击开始记录，转写逐行出现，散会后可结束或继续记录](docs/tencent-meeting.gif)

## 散会后，直接看最后怎么定。

打开会议先看结论和行动项。数字对不上？点时间就能展开原话、回听录音，或引用这段问助手。讨论过的图表和课件，AI 会挑出有用的几张，放到对应段落旁，点击就能看大图。

「待办」和「问助手」共用一个侧栏。核对完负责人和时间，再把任务加入清单。转写有更新时，可以对照新旧结论和原话。[会后阅读与核对](使用说明.md#会后阅读与核对)

## 你的会议，你的 AI。

用自己的 API Key，为实时摘要、会议助手和会后纪要分别选择模型。也可以给纪要单独指定看图模型，选择决策简报、课程笔记或项目复盘，再补充自己的写作要求。

在整理区点击标签就能查看依据、回到原话或修改标签。常用标签在同一项目里复用，打开「会议库 → 项目知识库」就能跨场检索。图文纪要可导出为单个 HTML 文件，离线也能查看配图。[使用方法](使用说明.md#标签与项目知识库)

支持 **DeepSeek、Gemini、OpenAI、Claude、豆包、Kimi、通义千问** 等服务，也能接入自定义 OpenAI 兼容接口。转写可以选云端豆包，或在 Mac 上运行 Qwen3-ASR。

![在模型设置中切换阿里百炼、OpenAI、Gemini 和 DeepSeek，获取模型列表并选择模型](docs/model-providers.gif)

FishMeeting 开源免费，无需购买腾讯会议的 AI 额度。云端服务按各家用量和套餐计费。[配置模型与服务](使用说明.md#第一次配置)

## 每一场会议，都值得被好好整理。

- **项目归档**　上次评审定了什么？按项目找回历次讨论。
- **逐句回听**　对数字有疑问？[点那句话，听原录音](使用说明.md#逐句回听与补转录音)。
- **录音导入**　[导入已有音视频](使用说明.md#导入已有录音)，也可以用保留的原录音补转。
- **专业词典**　把常用人名、行业术语和项目代号加入词典。
- **待办管理**　把会议里答应的事，放进待办清单。
- **纪要朗读**　通勤路上，用豆包 TTS 3.0 听完一场会的重点。

想把同一份记录写成项目周报或复习提纲？复制整理后的全文，配合[两份提示词示例](使用说明.md#按自己的格式整理记录)，让自己的模型按需要整理。

## 在 Windows 上安装

在 [Windows x64 发布页](https://github.com/Tauh8/FishMeeting/releases/tag/windows-v1.20.0) 下载 ZIP，完整解压后双击 fishmeeting.exe。声纹模型和运行库随包提供，请保留在程序旁边。

适用于 Windows 11 x64。首次使用请先配置豆包语音与大模型。Windows 版的界面和功能与上方 Mac 演示有差异，详见 [Windows 使用指南](Windows/README.md)。

## 在 Mac 上安装

适用于 Apple 芯片的 Mac，需 macOS 15 或更高版本。常规安装无需终端。

1. **下载。** 在 [FishMeeting 官方发布页](https://github.com/Tauh8/FishMeeting/releases/latest) 下载 `.dmg` 文件。手动升级前请先结束录制并退出旧版。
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

按 ⌘, 打开「设置 → 模型与服务」。在实时转写、录音导入和纪要朗读页分别查看开通入口，按需启用豆包流式语音识别 2.0 等火山引擎服务。然后添加语言模型服务商，填入自己的密钥，获取模型列表并选择默认模型。[详细步骤](使用说明.md)

会议资料默认保存在 `~/FishMeeting/meetings`，API 密钥和 FishMeeting 的 ChatGPT 登录凭证以明文保存在 `~/Library/Application Support/FishMeeting/Credentials/providers.json`。请勿分享该文件。升级时会一次性导入旧凭证，未完成时可在「设置 → 模型与服务」点「继续导入」。

云端识别、总结、朗读会向所选服务商发送相应音频或文字。提问时，会议助手模型会收到问题、相关转写和你选择的资料。开启点名背景或建议时，最近 90 秒的相关转写会发给助手模型。主动检查也会使用相关转写。这些自动分析默认关闭。会中结合截图默认关闭，会后可在生成时选择是否包含截图。启用后会发送会议拼图给所选看图模型。服务调用可能产生费用。请提前告知参会者并取得所需同意。点名提醒依赖转写，可能延迟或漏报。

## 自动更新

「设置 → 通用 → 应用更新」中可以手动检查，或让 FishMeeting 在启动时和使用期间每小时检查。发现新版会在右下角提示，不抢占当前窗口。可立即更新、明天提醒、取消下载或退出时安装。后台下载和测试版默认关闭。

[更新清单](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/updates/appcast.xml) 和 GitHub Releases 的 DMG 由 Sparkle 2 验证 Ed25519 签名。首次手动安装请从上面的官方发布页下载。

## 从源码运行

使用带 Swift 6.3 的 Xcode，首次构建需要联网下载依赖。调试构建不会启动正式版更新器。[版本发布指南](docs/RELEASING.md)

```sh
swift test -j 6
Scripts/package-companion.sh debug
open build/FishMeeting-调试.app
```

FishMeeting 基于 [JustSaid](https://github.com/bigbobro/JustSaid-public) 开发。保留[原始许可](LICENSE)和[第三方声明](Support/ThirdPartyNotices.txt)。上游语音 SDK 的下载地址和校验值记录在 [NativeSpeech](Dependencies/NativeSpeech) 中。
