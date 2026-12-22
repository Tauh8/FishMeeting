# FishMeeting 后端对照记录

Rust 正式版 1.21.0 基于原开发版 0.1.3。对照基准为切换前本地的 Swift macOS 版本。自 1.22.0 起两个版本共用会议库。Rust 入口在 `Windows/src/main.rs`，包含平台条件编译。本次验证的结论限于 macOS 构建。

## 可以复查的结果

从仓库根目录运行 `MacRust/verify-parity.sh`。脚本运行 Rust 格式与 Clippy 检查、Rust Release 测试。若同时有本地 Swift 对照测试，则一并运行。另运行 `MacRust/package.sh` 构建本机应用，校验依赖、应用签名和声纹运行库。测试用本机模拟服务和合成数据，无需个人密钥。

本地 Swift 用例 和 [Rust 用例](src/parity.rs) 都核对 [同一组样例](tests/backend.json)。其中包含四组豆包实时和文件识别参数、十条点名语句、七个识别事件、十一条双轨发言。请求比较排除了随机事件 ID。语音识别比较最终文字、起止时刻和保留下来的词，声纹匹配另有独立用例。其余测试分属各端，数量不能换算为一致率。

| 路径 | Swift 参考 | Rust 改动与验证 |
| --- | --- | --- |
| 实时转写 | DoubaoRealtimeProtocol、DoubaoAudioWindow、LiveReplayArchive | [传输](../Windows/src/audio/realtime.rs) 和 [时间轴](../Windows/src/audio/timeline.rs) 处理按轨重连、未确认音频、乱序或重复事件、同条草稿恢复和缺失字词时间。断线窗口为 60 秒。 |
| 声纹与双轨 | LiveSpeakerResolver、EchoDeduplicator | [声纹](../Windows/src/voice.rs) 在重连时保留说话人匹配线索，允许同一人多个样本，手动命名优先。[文字去重](src/echo.rs) 只作用于纪要和问答的工作副本。 |
| 会议提醒 | MeetingReminderFunction、MeetingReminderTool | [聊天工具](src/desktop/completion.rs) 在没有转写时也能创建任务。[本地规则和模型](src/reminders.rs) 共用一次性任务。纯语义任务先核对快总结配置。模型命中需要原话，误报重开后丢弃旧结果。 |
| 会议纪要 | LiveSummaryFeed、PostMeetingPipeline、MinutesIllustrations、SlideMinutes | [会中及终稿](src/minutes.rs) 独立调度。停止时作废旧请求，终稿按全场整理，保留自定标题。支持 Markdown 图注、段落地址、按需补排、缩图和拒绝后拆批。覆盖旧纪要前备份到会议的 history 目录。 |
| 录音文件 | DoubaoFileRecognition、DoubaoUpload | [文件识别](../Windows/src/service/recording.rs) 流式编码上传，提交后轮询。导入保留本地 WAV，重转需用户选择音轨。成功后备份旧转写和人物标注，保留原纪要。 |
| 会议检测与截屏 | MeetingSignals、MeetingSlides | [检测](src/detection.rs) 结合应用、音频活动和窗口标题。静音入会、短暂中断、手动停止和重复提示有模拟测试。画面稳定后才截取，暂停不写入新画面。 |
| 服务配置 | ProviderConfiguration、DoubaoSpeechOptions | [配置](src/providers.rs) 按角色共用，支持独立快总结、慢总结、助手、终稿，以及录音识别和朗读参数。变化到其他服务域名时不沿用旧密钥。 |
| 异常和保存 | DoubaoRealtimeDiagnostics、MeetingStore | [诊断日志](../Windows/src/audio/diagnostics.rs) 使用限长白名单、异步写入和轮转。会议快照在后台合并待写任务，临时文件写完后原子替换。 |

## 复查发现与修正

1. 重连握手期间音频窗口可能继续向前滑动。现于握手后重新确定可用起点。模拟积压 61 秒、握手期间再进 80 毫秒、首包后再进 160 毫秒，校验接收 752 包，起点为 1.08 秒。超出窗口的部分要从本地录音恢复，未承诺云端无损补传。
2. 缺少快总结模型时，纯语义条件曾显示已设置。已改为提示补配模型或提供关键词。模型漏回判断字段时，保留等待中的任务并提示下一轮再查。
3. 双轨发言可能跨过总结窗口起点。现先过滤回声再选取发言，原始录音和转写不变。单独测试时间窗边界、混合句与短回答。
4. 本地 HTTP 测试覆盖空转写时工具创建、拒绝截断的工具调用、重复命中去重、会中双路总结运行期间停止、最终文稿落盘与重读。另有测试验证迟到请求不能覆盖终稿。

## 仍有差异

- Rust 本地录音使用 16 kHz 单声道 WAV，每轨约 115 MB/小时。Swift 的录后压缩、音频级回声消除、音频设备切换恢复流程还未全部迁移。原始转写页仍可能看到双轨重复内容。
- Swift 的本机离线识别、原生 Anthropic Messages、ChatGPT 计划用量、联网检索等通道尚未全部实现。此版主要验证豆包语音和 OpenAI 兼容模型。
- 网页检测依赖可见窗口标题和音频信号。精确站点识别、未知应用回退、按应用排除和隐私时段尚不齐全。
- Swift 和 Rust 共享会议目录，Rust 可读取旧 M4A，新增音轨使用 WAV。[共享设置](src/shared.rs) 直接读写通用词典、项目词典、忽略列表、ReDimNet2+ 声纹、兼容服务的角色选择、语音参数及密钥。历史版本管理、导入任务进度和取消、跨会议检索、待办审核与导出仍有差异。
- 此次未用真实会议、外部付费模型、实际长时录制或 Windows 构建验证，无法据此推断真实环境的识别质量、回声消除效果或全量后端一致性。
