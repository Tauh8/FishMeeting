# FishMeeting 桌面架构

[Desktop](../Desktop) 是 macOS arm64 和 Windows x64 的唯一桌面工程。两个目标使用相同的 Cargo 清单、锁文件、入口、egui 页面、数据结构和测试入口。

| 职责 | 源码 |
| --- | --- |
| 界面、交互、助手对话和设置 | [desktop.rs](../Desktop/src/desktop.rs) 和 [desktop](../Desktop/src/desktop) |
| 纪要、提问、检索、工具与提醒 | [minutes](../Desktop/src/minutes)、[retrieval.rs](../Desktop/src/retrieval.rs)、[reminders.rs](../Desktop/src/reminders.rs) |
| 热词、声纹和配置 | [vocabulary.rs](../Desktop/src/vocabulary.rs)、[声纹匹配](../Desktop/src/voice.rs)、[火山引擎登记](../Desktop/src/voice/cloud.rs)、[shared](../Desktop/src/shared) |
| 录音时钟、转写、导入和存档 | [audio.rs](../Desktop/src/audio.rs)、[service](../Desktop/src/service)、[library.rs](../Desktop/src/library.rs) |
| 系统集成 | [platform](../Desktop/src/platform)、音频设备、系统权限、凭据缓存、文件操作及原生窗口入口 |

系统适配层负责获取设备和窗口、调用系统编解码器、定位字体与数据目录、访问操作系统偏好和检查更新。Mac 通过 Core Audio 和 ScreenCaptureKit 采集，Windows 使用 WASAPI 和 Win32。转写、说话人归并、词典选择、推理参数、图片选择、助手工具和存档行为由共享代码决定。旧格式的读取和迁移仍在使用。

## 如何复核共用率

在仓库根目录运行 `python3 Desktop/check_architecture.py`。分母为 `Desktop/src` 下两种目标合并去重的 Rust 生产源码行数。跳过测试、空行和独立注释，整份平台模块、其余模块中按平台编译的代码块及带平台条件的行都计入平台代码。脚本、外部依赖、图片、模型权重和安装器不参与统计。该指标衡量源码复用，不衡量运行时覆盖率。

CI 在生产代码共用率低于 90% 或 UI 和核心业务模块出现平台条件编译时失败。新增页面和业务规则应落在共享模块。系统 API 差异通过适配层提供数据或能力。

## 测试边界

- 两端执行 `cargo test --locked --release`。测试覆盖录音与暂停、重连、项目词条、云端声纹注册与匹配、配置迁移、纪要、工具调用、提醒、界面点击和更新。
- [端到端测试](../Desktop/src/e2e.rs) 以合成双声道 WAV 作为输入，通过本机 HTTP 服务模拟识别和大模型。正常路径跑到会议落盘并重开，失败路径检查余额不足、重试次数和原始文件。测试不依赖 API Key。
- 解压 Windows ZIP 和挂载 Mac DMG 后，直接运行包内程序的 `--self-test`，验证随包模型推理及两种尺寸下六个页面的无头渲染。Mac 额外检查 Sparkle。
- Mac 可在已获准的本地账户执行 `cargo test --release --locked library::tests::existing_archive -- --ignored --exact` 做历史会议库只读检查。CI 没有用户数据，默认跳过。
- 原生音频硬件、权限弹窗、真实会议软件和计费接口需要另行实机验收。

旧版源码、测试及独立打包脚本在[弃用分支](https://github.com/Tauh8/FishMeeting/tree/deprecated/desktop-split-1.24.1)。
