<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>Miss a moment. Pick up right where you left off.</strong></p>
<p align="center">An open-source AI meeting companion for Mac. Follow the conversation, see decisions take shape and ask questions as you go.</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>Download for Mac</strong></a> ·
  <a href="使用说明.md">Guide (Chinese)</a> ·
  <a href="README.md">中文说明</a>
</p>

## Read the minutes while the meeting is still going.

Glance at the current topic to catch up, then look back at earlier decisions. As people take on work, FishMeeting picks out the tasks, owners and deadlines.

![The discussion moves from launch metrics to user feedback. Five interviews appear on Lin Xia’s task list.](docs/meeting-highlights.gif)

## “Xia, which plan would you go with?”

You switched tabs to reply to a message. Now everyone’s waiting for your answer.

FishMeeting alerts you when your name comes up in the transcript. Once the speaker finishes, **Meeting Assistant** recaps the discussion and suggests a reply. Ask a follow-up and it carries over the original remark and the suggestion.

![A teammate calls Xia’s name. The assistant suggests starting with 200 people. Xia follows up to check which metric to review on Monday.](docs/name-alerts.gif)

Add your name and nicknames in [Name Alerts](使用说明.md#有人叫我时如何快速接上话) and choose **Context and suggestions**. By default you’ll only get a notification. FishMeeting won’t unmute you or speak on your behalf.

## “What time is the assignment due on Friday?”

Press **⌘J** to ask what to hand in. Follow up about the report requirements. Click a timestamp to check your instructor’s exact words, all while class continues.

![Meeting Assistant finds Friday’s 8 p.m. deadline for a one-page report, then highlights the instructor’s reminder to anonymize the interviewee.](docs/meeting-qa.gif)

In a meeting, right-click a remark to ask how the decision compares with last time. You can include a screenshot or earlier minutes from the same project. Continue in the meeting library afterwards and save an answer as a note or a task. [Explore Meeting Assistant](使用说明.md#会议助手)

## See what “this one” meant.

“Change the numbers in this table.” “Go with the design on the right.” “This problem will be on the exam.”

Pin the Tencent Meeting window in Picture in Picture. FishMeeting captures slide changes and major updates to the shared screen. After the meeting, a vision model can [use the images alongside the transcript](使用说明.md#让模型结合演示画面整理纪要) to fill in the details.

![Two captured slides supply the target activation rate and user count in the final minutes.](docs/slide-notes.gif)

## Put a name to “I’ll do it.”

Three colleagues can share a meeting account and still have separate voices in the transcript.

Doubao distinguishes speakers as they talk. Right-click to replay a line, then give Speaker 1 a name. The label updates across the transcript and carries through to the minutes you generate.

![Replay a sentence and name Speaker 1. Other lines with the same speaker label update too.](docs/speaker-names.gif)

## One click to start taking notes.

When FishMeeting detects a Tencent Meeting call, click the reminder to start recording. When the call ends, it reminds you to stop.

Your microphone stays off until you turn it on. No bot needs to join the call. [Set up call reminders](使用说明.md#腾讯会议开始和结束时提醒)

![A Tencent Meeting call triggers a prompt to record, followed by live transcription and a reminder to stop.](docs/tencent-meeting.gif)

## Your meeting. Your choice of AI.

Use your own API keys and choose separate models for live summaries, Meeting Assistant and final minutes.

Connect **DeepSeek, Gemini, OpenAI, Claude, Doubao, Kimi, Qwen** or a custom OpenAI-compatible endpoint. Transcribe in the cloud with Doubao or locally on your Mac with Qwen3-ASR.

![Switch providers, fetch the model list and select a model in settings.](docs/model-providers.gif)

FishMeeting is free and open source. It doesn’t use Tencent Meeting AI credits. Cloud providers may charge for usage. [Configure models and services](使用说明.md#第一次配置)

## Keep your meetings in order.

- **Projects** keep related discussions together.
- **Sentence playback** lets you [check the original recording](使用说明.md#逐句回听与补转录音) when a number sounds off.
- **Recording import** supports [existing audio and video](使用说明.md#导入已有录音). You can also transcribe a saved meeting recording again.
- **A personal dictionary** keeps names, acronyms and specialist terms handy.
- **Tasks** give you a place to follow up on commitments.
- **Read aloud** turns your minutes into a spoken recap with Doubao TTS 3.0.

Need a status report or a study outline? Copy the cleaned transcript into your preferred model with [one of these sample prompts](使用说明.md#按自己的格式整理记录).

## Install and update

FishMeeting requires an Apple silicon Mac running macOS 15 or later.

Download the DMG and SHA256SUMS from the [latest release](https://github.com/Tauh8/FishMeeting/releases/latest). In the download folder run `shasum -a 256 -c SHA256SUMS` and verify the result before opening the disk image. Drag FishMeeting to Applications. This build does not have an Apple Developer ID signature or notarization. For trusted, verified downloads, follow [Apple's instructions](https://support.apple.com/guide/mac-help/mh40616/mac) for opening the app.

Sparkle 2 verifies both the update feed and the downloaded package with Ed25519. Scheduled checks run on launch and hourly. Background downloads and beta releases are opt-in under General settings.

## First use

Open Settings → Models & Services to configure live or file recognition, speech synthesis, model providers, and default models. Files are stored under `~/FishMeeting/meetings`. The first upgrade retains the previous library and keeps using your existing Keychain entries.

Get consent before recording or sharing meeting content. Cloud providers receive the audio or text required for the features you use. Questions include relevant transcript excerpts and any material you choose to share. Optional name-alert assistance uses up to 90 seconds of recent transcript. Proactive checks also share relevant excerpts with the model. Both are off by default. When screenshots are available, **Include meeting screenshots** is on by default. Confirming sends the images to your selected model with your notes and transcript. Turn it off to keep images on your Mac. Name alerts depend on transcription accuracy and may be delayed.

## Build

Use Xcode with Swift 6.3. The first build downloads the pinned dependencies.

```sh
swift test -j 6
Scripts/package-companion.sh release
open build/FishMeeting.app
```

See the [Chinese setup guide](使用说明.md). FishMeeting is based on [JustSaid](https://github.com/bigbobro/JustSaid-public). See the [license](LICENSE) and [third-party notices](Support/ThirdPartyNotices.txt).
