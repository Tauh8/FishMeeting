# FishMeeting

FishMeeting is a meeting assistant for Apple silicon Macs running macOS 15 or later. It supports live system audio transcription, optional microphone input, speaker naming, local file import, project archives, summaries, and on-demand playback of minutes.

Open Settings → Models & Services to configure live or file recognition, speech synthesis, model providers, and default models. Files are stored under `~/FishMeeting/meetings`. The first upgrade retains the previous library and keeps using your existing Keychain entries.

[Download FishMeeting for Mac](https://github.com/Tauh8/FishMeeting/releases/latest) · [中文说明](README.md)

## Feature tour

![FishMeeting showing live transcription, speaker naming, slide capture, minutes and tasks, project filing, and recording import](docs/fishmeeting-demo.gif)

The 28-second tour uses a fictional meeting and the Chinese interface. Follow a conversation from live captions to named speakers and assigned tasks, then see how to file the meeting and import a recording.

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
