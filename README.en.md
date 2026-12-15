<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>Miss a moment. Pick up right where you left off.</strong></p>
<p align="center">An open-source AI meeting companion for Mac. Follow the conversation, see decisions take shape and ask questions as you go.</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>Download for Mac</strong></a> ·
  <a href="使用说明.md">Guide (Chinese)</a> ·
  <a href="README.md">中文说明</a>
</p>

![The live workspace shows a speaker-labeled transcript on the left and tasks on the right. Collapse the transcript to see topics, decisions and key figures.](docs/live-minutes.gif)

<p align="center"><sub>Apple silicon · macOS 15 or later · Demos use fictional conversations in the Chinese interface. Some actions are sped up.</sub></p>

## Read the minutes while the meeting is still going.

Glance at the current topic to catch up, then look back at earlier decisions. As people take on work, FishMeeting picks out the tasks, owners and deadlines.

![The discussion moves from launch metrics to user feedback. Five interviews appear on Lin Xia’s task list.](docs/meeting-highlights.gif)

## Ask a question without unmuting.

> **What was the difference between the two launch plans?**
>
> The first opens registration to everyone on Friday. The second starts with 200 people and waits for Monday’s review before expanding.
>
> **Which one did we pick?**
>
> The second. Invitations go out Thursday and access opens Friday at 10 a.m.

Ask about the meeting so far. Click a timestamp to check the original words, or follow up about a decision from an earlier meeting in the same project.

![In-meeting Q&A compares the two launch plans, cites the transcript and answers a follow-up question.](docs/meeting-qa.gif)

[In-meeting Q&A](使用说明.md#按自己的格式整理记录) is experimental. Enable it in General settings, then choose a Q&A model under Models & Services → Default Models.

## Get a heads-up when someone calls your name.

Your professor uses your full name. Your teammates use a nickname. Add both to [Name Alerts](使用说明.md#开会和上网课时提醒有人叫你).

While recording, FishMeeting can show a banner when the transcript picks up either name, even when you’re in another app. Switch to quiet highlighting when sharing your screen.

![FishMeeting shows a banner for a nickname at work and a full name during class.](docs/name-alerts.gif)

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

Use your own API keys and choose separate models for live summaries, Q&A and final minutes.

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

Get consent before recording or sharing meeting content. Cloud providers receive the audio or text required for the features you use. Questions may include relevant transcript excerpts and prior minutes from the same project. When screenshots are available, **Include meeting screenshots** is on by default. Confirming sends the images to your selected model with your notes and transcript. Turn it off to keep images on your Mac. Name alerts depend on transcription accuracy and may be delayed.

## Build

Use Xcode with Swift 6.3. The first build downloads the pinned dependencies.

```sh
swift test -j 6
Scripts/package-companion.sh release
open build/FishMeeting.app
```

See the [Chinese setup guide](使用说明.md). FishMeeting is based on [JustSaid](https://github.com/bigbobro/JustSaid-public). See the [license](LICENSE) and [third-party notices](Support/ThirdPartyNotices.txt).
