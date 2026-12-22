## 一套桌面版，两端同步更新

- 在 Windows 上也能用 Mac 版的会议助手。引用原话提问，点击回答里的时间戳回到转写，或让助手在提到某件事时提醒你。
- 实时摘要、图文纪要、待办、项目词典、说话人命名与 ReDimNet2+ 声纹匹配共用同一套实现。
- 升级后沿用本机已有会议和兼容配置。修复 Windows 旧导入音轨查找和暂停期间静音补帧导致的时间偏移。
- 语音服务返回余额不足时可以查看原因。录音导入失败会保留原文件，不再留下空白会议。

## 下载与升级

先结束录制并退出旧程序。公开版需使用自己的模型配置，已有配置保存在各自电脑上。

| 系统 | 下载文件 | 安装 |
| --- | --- | --- |
| Apple 芯片 Mac，macOS 15 及以上 | `FishMeeting-1.25.0-arm64.dmg` | 打开后拖入「应用程序」，已有支持 Sparkle 的版本可在应用内更新 |
| Windows 11 x64 | `FishMeeting-1.25.0-windows-x64.zip` | 完整解压到新目录，运行 `fishmeeting.exe` |

Mac 版使用本地签名，未经 Apple 公证。Windows 版检查到更新后可前往发布页下载。两端的校验文件分别为 `SHA256SUMS` 和 `SHA256SUMS-windows`。

[安装指引](https://github.com/Tauh8/FishMeeting#在-mac-上安装) · [使用指南](https://github.com/Tauh8/FishMeeting/blob/main/Desktop/README.md) · [反馈问题](https://github.com/Tauh8/FishMeeting/issues)
