## FishMeeting 1.21.0 · macOS 正式版

适用于 Apple 芯片 Mac，需 macOS 15 或更高版本。下载 **FishMeeting-1.21.0-arm64.dmg**，打开后将 FishMeeting 拖入「应用程序」。本版使用本机签名，未经 Apple 公证。首次打开如提示无法验证开发者，请核对来源和 SHA256SUMS，按磁盘映像中的安装说明操作。

### 会议中

- 加入会议或网页课堂时，可以选择项目开始记录。默认仅录电脑声音，按需开启麦克风。
- 使用豆包实时转写、项目热词和本地声纹识别。支持断线补传，断线超过 60 秒时可从本地录音补转。
- 听到名字时提醒你。也可以直接对会议助手说「老师宣布下课的时候提醒我」。误报后可继续等待。
- 在当前话题里跟上讨论，随时提问。选中演示窗口后，可把讲解中的重点画面放进纪要正文。

### 散会后

按句回听、确认发言人、整理行动项，或用豆包朗读纪要。可以导入录音，也可以选取已保留的音轨重新转写。

### 从旧版切换

**Rust 成为 Mac 正式版。Swift 版暂停维护，源码和 [1.19.0 安装包](https://github.com/Tauh8/FishMeeting/releases/tag/v1.19.0) 保留。** 如果需要继续查阅旧会议，请在安装前退出旧版，并将原应用重命名为 FishMeeting Swift.app。两版的会议库、词典和声纹独立保存，不会自动迁移。可在「设置 → 模型与服务」导入兼容配置。已使用 fishmeeting-rust 的用户沿用原数据目录。

Rust 版目前从 GitHub 手动更新。使用云端服务需自行配置 API Key，费用由对应服务商收取。请在获得参会者同意后录音或共享画面。

[使用指南](https://github.com/Tauh8/FishMeeting/blob/main/MacRust/README.md) · [Windows x64 下载](https://github.com/Tauh8/FishMeeting/releases/tag/windows-v1.20.0)
