<p align="center"><img src="Support/Brand/FishMeeting-Icon.png" width="92" alt="FishMeeting"></p>
<h1 align="center">FishMeeting</h1>
<p align="center"><strong>Miss a moment. Pick up right where you left off.</strong></p>
<p align="center">An open-source AI meeting companion for Mac and Windows. Follow the conversation, see decisions take shape and ask questions as you go.</p>
<p align="center">
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>Download for Mac</strong></a> ·
  <a href="https://github.com/Tauh8/FishMeeting/releases/latest"><strong>Download for Windows x64</strong></a> ·
  <a href="Desktop/README.md">Guide (Chinese)</a> ·
  <a href="README.md">中文说明</a>
</p>

**One meeting assistant for Mac and Windows.** Both platforms share the interface, transcription, minutes, dictionary and voice matching. Meetings and settings stay on each device. [Upgrade guide](Desktop/README.md) · [Retired clients and tests](https://github.com/Tauh8/FishMeeting/tree/deprecated/desktop-split-1.24.1)

## Follow the discussion

Start a recording from a meeting prompt, choose a project dictionary and watch the current topic and action items take shape. The microphone starts off. Give speakers names, replay individual lines and register local voice profiles with consent.

![Live summaries and action items](docs/meeting-highlights.gif)

## Catch your name and your next cue

Ask the assistant to alert you when class ends, or use your name alert to prepare a reply. A false alarm can be dismissed while keeping the reminder active.

![Answer suggestions after a name alert](docs/name-alerts.gif)

## Go back to the evidence

Ask when an assignment is due and jump to the relevant line. Select a presentation window to capture slide changes. With image sharing enabled, a vision model can place charts alongside the discussion in your minutes.

![Meeting questions with references](docs/meeting-qa.gif)

Demos use fictional meetings and an earlier interface. See the [desktop guide](Desktop/README.md) for current controls.

## Install on Windows

Download the ZIP from the [Windows x64 release](https://github.com/Tauh8/FishMeeting/releases/latest). Extract the entire folder and open fishmeeting.exe. Keep the bundled voice model and DLLs next to the executable.

Requires Windows 11 x64. Quit the older version before upgrading. Extract to a fresh directory and open the app to import existing data.

## Install on Mac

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

## First use

In Settings, configure Doubao speech recognition and synthesis and choose DeepSeek or any OpenAI-compatible chat endpoint for live updates, questions and minutes. If you already set these up in the Swift app, the Mac app picks them up automatically.

On Mac, meetings and dictionaries live in `~/FishMeeting`. Voice profiles and credentials live in `~/Library/Application Support/FishMeeting`. Windows stores data in `%LOCALAPPDATA%\FishMeeting`. Keep plaintext API keys and settings backups private. Get consent before recording. Cloud services receive the audio, text and optional screenshots needed for the features you enable and may charge for usage.

## Updates and builds

Both apps check for updates at launch and hourly. Windows links to the new ZIP. Mac supports background downloads, beta versions and signed updates via Sparkle 2. See [build instructions](docs/RELEASING.md) for Windows. On Apple silicon with the Xcode command line tools and Rust 1.97.1 installed, run the following commands from the repository root.

```sh
Desktop/package.sh
open build/macos-rust/FishMeeting.app
```

[Desktop source](Desktop) · [Architecture and tests](docs/ARCHITECTURE.md) · [License](LICENSE) · [Third-party notices](Support/ThirdPartyNotices.txt)

FishMeeting builds on [JustSaid](https://github.com/bigbobro/JustSaid-public).
