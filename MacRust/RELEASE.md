## 在同一页下载 Mac 和 Windows 版

| 系统 | 下载文件 | 安装 |
| --- | --- | --- |
| macOS 15 及以上，Apple 芯片 | [FishMeeting-1.23.0-arm64.dmg](https://github.com/Tauh8/FishMeeting/releases/download/desktop-v1.23.0/FishMeeting-1.23.0-arm64.dmg) | 打开磁盘映像，将 FishMeeting 拖入「应用程序」 |
| Windows 11 x64 | [FishMeeting-1.23.0-windows-x64.zip](https://github.com/Tauh8/FishMeeting/releases/download/desktop-v1.23.0/FishMeeting-1.23.0-windows-x64.zip) | 完整解压，双击 fishmeeting.exe，保留同目录的模型和 DLL |

## 换到 Mac Rust 版，接着上次的工作

- 打开原会议库，直接沿用通用词典、项目词典、别名和已忽略的建议。
- 已登记的 ReDimNet2+ 声纹继续用于识别。旧 Rust 版新增的词条和声纹会自动合并。
- 沿用豆包实时转写、录音文件识别和朗读设置，以及 DeepSeek 等 OpenAI 兼容服务的模型与密钥。无需手动导入。

切换前请结束录制并退出旧应用。Mac Rust 1.22.0 可通过「设置 → 通用 → 软件更新」升级。首次安装请看 [Mac 安装说明](https://github.com/Tauh8/FishMeeting/blob/desktop-v1.23.0/Support/安装说明.txt)。Mac 和 Windows 分别保留本机数据。

[Mac 使用指南](https://github.com/Tauh8/FishMeeting/blob/desktop-v1.23.0/MacRust/README.md) · [Windows 使用指南](https://github.com/Tauh8/FishMeeting/blob/desktop-v1.23.0/Windows/README.md)
