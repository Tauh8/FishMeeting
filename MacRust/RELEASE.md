## 一个会议库，继续上次的工作

Rust 版现在直接打开原来的 Mac 会议库。打开会议库就能查找已有项目、转写、纪要和演示画面，点击时间戳回听原录音。Rust 1.21.0 和开发版的会议会在首次启动时自动并入。同名会议按编号区分，编号冲突时保留原文件并提示。

## 自动更新

启动时及使用期间每小时检查一次更新。发现新版本后，右下角会出现提示。可以立即更新、明天提醒、取消下载，或在退出时安装。录音和纪要任务进行时会暂缓重启。

在「设置 → 通用 → 软件更新」中可手动检查，或选择后台下载和接收测试版。更新清单和安装包均通过 Sparkle 2 验证签名。

## 安装

适用于 Apple 芯片和 macOS 15 及以上。请先结束录制并退出旧应用，下载 **FishMeeting-1.22.0-arm64.dmg**，将 FishMeeting 拖入「应用程序」。此前的 Rust 版需要手动安装这一次，后续版本可自动更新。Swift 版仍暂停维护，原安装包和源码保留。

会议保存在 `~/FishMeeting/meetings`。词典、声纹和模型偏好沿用 Rust 版配置。应用使用本机签名，未经 Apple 公证。首次打开请参阅[安装说明](https://github.com/Tauh8/FishMeeting/blob/main/Support/安装说明.txt)。

[使用指南](https://github.com/Tauh8/FishMeeting/blob/main/MacRust/README.md) · [Windows x64 下载](https://github.com/Tauh8/FishMeeting/releases/tag/windows-v1.20.0)
