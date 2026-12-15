<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center">An AI meeting assistant for Mac that takes notes as you talk.</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest">Download for Mac</a> ·
  <a href="#feature-tour">Full tour</a> ·
  <a href="使用说明.md">Guide (Chinese)</a> ·
  <a href="README.md">中文说明</a>
</p>

## Key features

- **Tencent Meeting detection and one-click recording.** When FishMeeting detects a call, click the banner to start recording. Your microphone stays off by default. A second reminder lets you stop when the call ends.
- **Live transcription by speaker.** Doubao Streaming ASR 2.0 distinguishes speakers. Right-click a line to replay it or name the speaker. The minutes use the names you assign.
- **Live minutes.** Follow the current discussion, review decisions and key figures by topic, and see tasks appear with owners and deadlines.

![Live minutes in the Chinese interface showing discussion highlights and assigned tasks as speakers agree to build a dashboard and interview users](docs/live-minutes.gif)

[View the live minutes demo](https://raw.githubusercontent.com/Tauh8/FishMeeting/main/docs/live-minutes.gif) · 14 seconds · A fictional meeting shown at faster speed

## Feature tour

**Hearing your name in a meeting or an online class?** Add your name and nicknames, then enable name alerts. During recording, a match in the other participants’ speech can trigger a quiet highlight or a top-of-screen banner while FishMeeting is in the background. You can also enable a chime. Doubao live transcription supports name alerts from version 1.17.1.

![FishMeeting showing call and name alerts, live transcription, speaker naming, slide capture, minutes and tasks, project filing, and recording import](docs/fishmeeting-demo.gif)

The 39-second tour uses fictional meeting and classroom scenarios in the Chinese interface.

In the full transcript, replay any turn or right-click a sentence to hear the original recording. For missing or incomplete transcripts, select the saved system audio or microphone track and confirm before uploading to Doubao File Recognition 2.0. Each track is billed separately. Results stay in the same meeting. A successful replacement backs up the previous transcript and speaker labels.

When a meeting has screenshots, **Include meeting screenshots** is on by default in the minutes dialog. Confirming sends contact sheets to your selected vision model along with the transcript and notes. Turn it off to keep the images on your Mac. Large requests may require extra calls.

## Install and update

FishMeeting requires an Apple silicon Mac running macOS 15 or later.

Download the DMG and SHA256SUMS from the [latest release](https://github.com/Tauh8/FishMeeting/releases/latest). In the download folder run `shasum -a 256 -c SHA256SUMS` and verify the result before opening the disk image. Drag FishMeeting to Applications. This build does not have an Apple Developer ID signature or notarization. For trusted, verified downloads, follow [Apple's instructions](https://support.apple.com/guide/mac-help/mh40616/mac) for opening the app.

Sparkle 2 verifies both the update feed and the downloaded package with Ed25519. Scheduled checks run on launch and hourly. Background downloads and beta releases are opt-in under General settings.

## First use

Open Settings → Models & Services to configure live or file recognition, speech synthesis, model providers, and default models. Files are stored under `~/FishMeeting/meetings`. The first upgrade retains the previous library and keeps using your existing Keychain entries.

## Build

Use Xcode with Swift 6.3. The first build downloads the pinned dependencies.

```sh
swift test -j 6
Scripts/package-companion.sh release
open build/FishMeeting.app
```

See the [Chinese setup guide](使用说明.md). FishMeeting is based on [JustSaid](https://github.com/bigbobro/JustSaid-public). See the [license](LICENSE) and [third-party notices](Support/ThirdPartyNotices.txt).
