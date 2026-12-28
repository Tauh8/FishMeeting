## FishMeeting 1.27.1 · Windows 稳定性与体验修复

- **修复 Windows 文件管理与局域网扫码同步**　修复设置页「打开会议文件夹」与「显示文件」在资源管理器下的路径解析与定位问题；局域网扫码同步在开启代理 TUN 虚拟网卡时优先绑定真实物理局域网 IPv4，解决手机无法连接的问题。
- **Windows 原生 Media Foundation 音视频编解码**　支持直接解码 `.mp4` / `.m4a` / `.mov` / `.m4v` / `.aac` / `.wma` 等本地音视频，非流式录音文件识别自动压缩为 AAC `.m4a` 上传（大幅减小上传体积，精简系统自动回退 WAV）。
- **改进 Windows 录音同步、窗口枚举与更新检查**　修复 WASAPI 静音内录的时长漂移与静音暂停处理、关闭临时文件句柄后再执行原子重命名、过滤后台挂起的 UWP 隐藏窗口、搜索框快捷键提示适配 `Ctrl F`、兼容 COM STA 线程与开机初期计时器，并在 GitHub API 匿名限流时自动回退至 Release 页面校验更新。
- 包含 **1.27.0** 全部能力：火山引擎云端声纹识别、Word (`.docx`) 与 Markdown 图文纪要导出、会中补充材料与新版会议助手。

## 下载与升级

先结束录制并退出旧程序。已有配置可继续使用。公开版不包含私人模型配置，使用邀请时需要邀请人提供的邀请文件和邀请码。

| 系统 | 下载文件 | 安装 |
| --- | --- | --- |
| Apple 芯片 Mac，macOS 15 及以上 | `FishMeeting-1.27.1-arm64.dmg` | 打开后拖入「应用程序」，已有支持 Sparkle 的版本可在应用内更新 |
| Windows 11 x64 | `FishMeeting-1.27.1-windows-x64.zip` | 完整解压到新目录，运行 `fishmeeting.exe` |

Mac 版的签名与公证状态请以对应发布页为准。Windows 版检查到更新后可前往发布页下载。两端的校验文件分别为 `SHA256SUMS` 和 `SHA256SUMS-windows`。

[安装指引](https://github.com/Tauh8/FishMeeting#在-mac-上安装) · [使用指南](https://github.com/Tauh8/FishMeeting/blob/main/Desktop/README.md) · [反馈问题](https://github.com/Tauh8/FishMeeting/issues)
