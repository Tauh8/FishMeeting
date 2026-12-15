<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>Hear when you're called on. Catch up on the discussion. Know who agreed to what.</strong></p>
<p align="center">Open-source meeting assistant for Apple silicon Macs · macOS 15+</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest">Download for Mac</a> ·
  <a href="#feature-tour">39-second tour</a> ·
  <a href="使用说明.md">Guide (Chinese)</a> ·
  <a href="README.md">中文说明</a>
</p>

## You switch tabs for a moment. Now everyone is waiting for your answer.

> **In class** “Alex Rivera, can you walk us through step two?”
>
> **In a team meeting** “Alex, which of those two options would you pick?”

Add your full name and nickname to **Name Alerts**. Once recording starts, FishMeeting can show a banner and play a chime when the live transcript picks up either name, even while you're in another app. Switch to a quiet highlight when sharing your screen.

**Heard your name but missed the question?** Check the live summary for what people just said. Browse earlier topics to compare the two options, then check the task list for owners and deadlines.

![Live minutes in the Chinese interface showing discussion highlights and assigned tasks as speakers agree to build a dashboard and interview users](docs/live-minutes.gif)

[Watch live minutes separately](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/live-minutes.gif) · 14 seconds · A fictional meeting shown at faster speed

## What gets lost between joining a call and sending the recap?

**The first ten minutes.** When FishMeeting detects a Tencent Meeting call, click the reminder to start recording. You'll get another reminder when the call ends. Your microphone stays off by default. Name alerts work with incoming audio alone.

**Who said “I'll take it”?** Three colleagues might share one laptop. Doubao can distinguish speakers in the incoming audio. Right-click a line to replay it, then give Speaker 2 a name while the meeting is still in progress. The minutes use your labels, independent of the name on the meeting account.

**The slide behind “this will be on the exam.”** Pin the meeting window in Picture in Picture. FishMeeting captures slide changes, and you can take a screenshot manually. A vision model can use those images alongside the transcript to identify the problem on the slide or the design on the right.

**A different recap for each reader.** Enable experimental meeting Q&A in General settings, choose a model, and ask in the sidebar while the call is live.

- **For your manager** “In three sentences, summarize the decision, the biggest risk and what still needs approval.”
- **For the team** “List the tasks, owners and deadlines. Flag anything still undecided.”
- **Class** “Which topics did the instructor explicitly say would be on the exam? When is the assignment due?”

Choose Chinese or bilingual Chinese and English minutes. For a specific report format, copy the cleaned transcript into your preferred model with your own instructions. The [guide includes sample prompts in Chinese](使用说明.md#按自己的格式整理记录).

### Already paying for a model API?

FishMeeting uses your own services without drawing on Tencent Meeting's AI allowance. Transcribe locally with Qwen3-ASR or connect Doubao. Choose models separately for live summaries, topic summaries and final minutes, including DeepSeek and custom OpenAI-compatible endpoints. Cloud providers may charge for usage.

## Feature tour

Watch a meeting and an online class from the first call reminder through speaker labeling, slide capture, minutes and project filing.

![FishMeeting showing call and name alerts, live transcription, speaker naming, slide capture, minutes and tasks, project filing, and recording import](docs/fishmeeting-demo.gif)

[Watch the full demo separately](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/fishmeeting-demo.gif) · 39 seconds · Fictional scenarios in the Chinese interface

- **Missing transcript?** Select the original audio tracks and confirm before uploading them to Doubao File Recognition 2.0. Each track is billed separately. A successful replacement backs up your previous transcript and speaker labels. You can also import existing recordings.
- **Unsure about a number?** Search the transcript and replay the original sentence.
- **Looking for last week's decision?** Browse meetings by project or listen to the minutes with Doubao TTS 3.0.

## Install and update

FishMeeting requires an Apple silicon Mac running macOS 15 or later.

Download the DMG and SHA256SUMS from the [latest release](https://github.com/Tauh8/FishMeeting/releases/latest). In the download folder run `shasum -a 256 -c SHA256SUMS` and verify the result before opening the disk image. Drag FishMeeting to Applications. This build does not have an Apple Developer ID signature or notarization. For trusted, verified downloads, follow [Apple's instructions](https://support.apple.com/guide/mac-help/mh40616/mac) for opening the app.

Sparkle 2 verifies both the update feed and the downloaded package with Ed25519. Scheduled checks run on launch and hourly. Background downloads and beta releases are opt-in under General settings.

## First use

Open Settings → Models & Services to configure live or file recognition, speech synthesis, model providers, and default models. Files are stored under `~/FishMeeting/meetings`. The first upgrade retains the previous library and keeps using your existing Keychain entries.

Get consent before recording or sharing meeting content. When screenshots are available, **Include meeting screenshots** is on by default. Confirming sends the images to your selected model with your notes and transcript. Turn it off to keep images on your Mac. Name alerts depend on transcription accuracy and may be delayed.

## Build

Use Xcode with Swift 6.3. The first build downloads the pinned dependencies.

```sh
swift test -j 6
Scripts/package-companion.sh release
open build/FishMeeting.app
```

See the [Chinese setup guide](使用说明.md). FishMeeting is based on [JustSaid](https://github.com/bigbobro/JustSaid-public). See the [license](LICENSE) and [third-party notices](Support/ThirdPartyNotices.txt).
