# FishMeeting

FishMeeting is a meeting assistant for Apple silicon Macs running macOS 15 or later. It supports live system audio transcription, optional microphone input, speaker naming, local file import, project archives, summaries, and on-demand playback of minutes.

Open Settings → Models & Services to configure live or file recognition, speech synthesis, model providers, and default models. Files are stored under `~/FishMeeting/meetings`. The first upgrade retains the previous library and keeps using your existing Keychain entries.

[Download FishMeeting for Mac](https://github.com/Tauh8/FishMeeting/releases/latest) · [中文说明](README.md)

## Meeting and classroom reminders

**Joining a Tencent Meeting call?** When FishMeeting detects an active call, you can start recording from the reminder or dismiss it. When the call ends, you can stop or continue recording. Opening the app alone does not start recording.

**Hearing your name in a meeting or an online class?** Add your name and nicknames, then enable name alerts. During recording, a match in the other participants’ speech can trigger a quiet highlight or a top-of-screen banner while FishMeeting is in the background. You can also enable a chime. Doubao live transcription supports name alerts from version 1.17.1.

## Feature tour

![FishMeeting showing call and name alerts, live transcription, speaker naming, slide capture, minutes and tasks, project filing, and recording import](docs/fishmeeting-demo.gif)

The 39-second tour uses fictional meeting and classroom scenarios in the Chinese interface.

## Install and update

Download the DMG and SHA256SUMS from the [latest release](https://github.com/Tauh8/FishMeeting/releases/latest). In the download folder run `shasum -a 256 -c SHA256SUMS` and verify the result before opening the disk image. Drag FishMeeting to Applications. This build does not have an Apple Developer ID signature or notarization. For trusted, verified downloads, follow [Apple's instructions](https://support.apple.com/guide/mac-help/mh40616/mac) for opening the app.

Sparkle 2 verifies both the update feed and the downloaded package with Ed25519. Scheduled checks run on launch and hourly. Background downloads and beta releases are opt-in under General settings.

## Build

Use Xcode with Swift 6.3. The first build downloads the pinned dependencies.

```sh
swift test -j 6
Scripts/package-companion.sh release
open build/FishMeeting.app
```

See the [Chinese setup guide](使用说明.md). FishMeeting is based on [JustSaid](https://github.com/bigbobro/JustSaid-public). See the [license](LICENSE) and [third-party notices](Support/ThirdPartyNotices.txt).
