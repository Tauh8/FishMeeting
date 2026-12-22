<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>Miss a moment. Pick up right where you left off.</strong></p>
<p align="center">An open-source AI meeting companion for Mac and Windows. Follow the conversation, see decisions take shape and ask questions as you go.</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>Download for Mac</strong></a> ·
  <a href="https://github.com/Tauh8/FishMeeting/releases/tag/windows-v1.20.0"><strong>Download for Windows x64</strong></a> ·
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

Choose a meeting, browser-based class or presentation window. FishMeeting captures slide changes in the background. Open Screenshots in the live notes or meeting details to browse them by time. After the meeting, a vision model can [use the images alongside the transcript](使用说明.md#让模型结合演示画面整理纪要) to fill in the details.

![Two captured slides supply the target activation rate and user count in the final minutes.](docs/slide-notes.gif)

## See what was decided.

Start with decisions and next steps. Select a timestamp to read or replay the original exchange, or ask a follow-up in the side panel. When you include screenshots, the assistant can place a relevant chart or slide beside the passage it explains. Click to enlarge it.

Review tasks before adding them, compare revised conclusions with their sources, and save a writing template for each project.

## Put a name to “I’ll do it.”

Three colleagues can share a meeting account and still have separate voices in the transcript.

Doubao distinguishes speakers as they talk. Right-click to replay a line, then give Speaker 1 a name. The label updates across the transcript and carries through to the minutes you generate.

![Replay a sentence and name Speaker 1. Other lines with the same speaker label update too.](docs/speaker-names.gif)

## One click to start taking notes.

FishMeeting uses audio activity and window titles to recognize meetings and online classes, even when you join muted. Pick a project and confirm slide capture in the reminder, then start recording.

Leave the title blank and the minutes model will name the meeting from the discussion. Your own titles are preserved.

Your microphone stays off until you turn it on. No bot needs to join the call. [Set up call reminders](使用说明.md#会议和网课检测)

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

## Install on Windows

Download the ZIP from the [Windows x64 release](https://github.com/Tauh8/FishMeeting/releases/tag/windows-v1.20.0). Extract the entire folder and open fishmeeting.exe. Keep the bundled voice model and DLLs next to the executable.

This build targets Windows 11 x64. The screenshots above show the Mac app. See the [Windows guide in Chinese](Windows/README.md) for features and setup.

## Install and update on Mac

Requires an Apple silicon Mac running macOS 15 or later. Standard installation requires no Terminal commands.

1. Download the `.dmg` from [FishMeeting’s official releases](https://github.com/Tauh8/FishMeeting/releases/latest). If upgrading manually, finish any recording and quit FishMeeting first.
2. Open the disk image and drag FishMeeting into **Applications**.
3. Wait for the copy to finish, eject the disk image, then open FishMeeting from **Applications** in Finder.

**If macOS cannot verify the developer**

This build lacks Apple Developer ID signing and notarization. Only proceed if you have confirmed the source and trust this download. Dismiss the alert, go to **System Settings → Privacy & Security**, scroll to **Security** and choose **Open Anyway** next to FishMeeting. Authenticate if prompted, then click **Open**. The option is available for one hour after you try to open the app. [See Apple’s illustrated instructions](https://support.apple.com/en-us/102445).

<details>
<summary>If macOS says “FishMeeting is damaged and can’t be opened”</summary>

Download a fresh copy from the official release and reinstall it first. If the message persists, type `shasum -a 256` and a space in Terminal, drag in the DMG and press Return. Compare the result with `SHA256SUMS` from that release. Do not run the command below if the checksum differs or macOS explicitly reports malware.

Only if the checksum matches, you trust this build and you have copied it to Applications, run this line. It checks the app bundle’s signature integrity first and only then removes the download quarantine attribute from FishMeeting.

```sh
codesign --verify --deep --strict /Applications/FishMeeting.app && xattr -d com.apple.quarantine /Applications/FishMeeting.app
```

Open FishMeeting again from Applications. `No such xattr` means the attribute is absent. If verification fails or the app still won’t open, [report the issue](https://github.com/Tauh8/FishMeeting/issues).

</details>

Sparkle 2 verifies both the update feed and the downloaded package with Ed25519. Scheduled checks run on launch and hourly. Background downloads and beta releases are opt-in under General settings.

## First use

Open Settings → Models & Services to configure live or file recognition, speech synthesis, model providers, and default models. Files are stored under `~/FishMeeting/meetings`. FishMeeting stores API keys and its ChatGPT login credentials in plaintext in `~/Library/Application Support/FishMeeting/Credentials/providers.json`. Keep this file private. On upgrade, the app imports its old Keychain entries once and preserves any newer local values. To resume an interrupted import, go to Settings → Models & Services and select Continue Import.

Get consent before recording or sharing meeting content. Cloud providers receive the audio or text required for the features you use. Questions include relevant transcript excerpts and any material you choose to share. Optional name-alert assistance uses up to 90 seconds of recent transcript. Proactive checks also share relevant excerpts with the model. Both are off by default. When screenshots are available, **Include meeting screenshots** is on by default. Confirming sends the images to your selected model with your notes and transcript. Live image analysis is a separate opt-in. Disable both options to keep screenshots local during summarization. You can select a separate vision model, set writing preferences, edit suggested tags, search across meetings by project, and export illustrated minutes as a self-contained HTML file. Name alerts depend on transcription accuracy and may be delayed.

## Build

Use Xcode with Swift 6.3. The first build downloads the pinned dependencies.

```sh
swift test -j 6
Scripts/package-companion.sh release
open build/FishMeeting.app
```

See the [Chinese setup guide](使用说明.md). FishMeeting is based on [JustSaid](https://github.com/bigbobro/JustSaid-public). See the [license](LICENSE) and [third-party notices](Support/ThirdPartyNotices.txt).
