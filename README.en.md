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

[Preview the new home screen](docs/desktop-home.png) · [Upgrade guide](Desktop/README.md) · [Retired clients and tests](https://github.com/Tauh8/FishMeeting/tree/deprecated/desktop-split-1.24.1)

## Follow the discussion as it happens

Choose a project on the home screen and start recording. See what people are discussing now, then check the action items for owners and deadlines. System audio and microphone audio use separate tracks. The microphone starts off.

![Start a recording from the home screen and watch the discussion turn into decisions and assigned tasks](docs/meeting-highlights.gif)

*These demos use fictional meetings and classes to preview the new desktop interface. Some changes are not yet in the [current release](https://github.com/Tauh8/FishMeeting/releases/latest).*

## “Xia, which option would you pick?”

When someone says your name, FishMeeting highlights the question. Click to draft a reply based on the discussion, then ask a follow-up about the numbers behind it.

![A name alert leads to a suggested reply and a follow-up about activation rates](docs/name-alerts.gif)

You can also ask the assistant to alert you when class ends. If someone just mentions the end time, mark it as a false alarm to keep listening.

## What time on Friday is the assignment due?

Ask the assistant, then click a timestamp in the answer to jump to the instructor’s exact words. Check the deadline, file format and submission instructions in context.

![Ask about a deadline and jump from the answer to the highlighted transcript line](docs/meeting-qa.gif)

## What did the blue bar mean?

Select the presentation window on the home screen. FishMeeting captures a slide once the picture settles. New configurations send captured slides to your minutes model by default. You can turn this off in the default model settings. With a vision model selected, your minutes can include the chart next to the conclusion, even if nobody read out the numbers.

![The captured chart appears in the relevant paragraph, showing 48% activation against a 60% target](docs/slide-notes.gif)

## Several speakers, one meeting account

Click a timestamp in the minutes to hear the original recording and see the speaker and transcript in a small popover. Right-click to jump to the highlighted line in the transcript.

In the transcript, select the speaker label, enter a name and apply it to every line with that speaker ID in this meeting.

![Replay a line and rename the same speaker throughout the transcript](docs/speaker-names.gif)

## Remember the project vocabulary and familiar voices

Add names, products and acronyms to a project dictionary. Pick that project before recording to prioritize those terms in live transcription. With consent, register a single-speaker sample with Volcengine or link an existing voiceprint ID. Live transcription and imported recordings show the names of matched speakers.

![Review project terms and switch to the voice library](docs/project-voices.gif)

## Use one model for all four tasks or choose them individually

The new welcome screen lets you enter an invitation code, configure your own provider or set up later. Change the model for all four tasks at once, or switch just the assistant and keep the same model for minutes.

![Choose a setup method, browse providers and assign models to summaries, topics, minutes and chat](docs/model-setup.gif)

## Install on Windows

Download the ZIP from the [Windows x64 release](https://github.com/Tauh8/FishMeeting/releases/latest). Extract the entire folder and open fishmeeting.exe.

Requires Windows 11 x64. Quit the older version before upgrading. Extract to a fresh directory and open the app to import existing data.

## Install on Mac

Requires an Apple silicon Mac running macOS 15 or later. Standard installation requires no Terminal commands.

1. Download the `.dmg` from [FishMeeting’s official releases](https://github.com/Tauh8/FishMeeting/releases/latest). If upgrading manually, finish any recording and quit FishMeeting first.
2. Open the disk image and drag FishMeeting into **Applications**.
3. Wait for the copy to finish, eject the disk image, then open FishMeeting from **Applications** in Finder.

For notarized downloads, choose **Open** if prompted on first launch.

<details>
<summary>Older builds and local previews with an unverified developer alert</summary>

Older builds and local previews may lack Developer ID signing or notarization. Only proceed if you have confirmed the source and trust this download. Dismiss the alert, go to **System Settings → Privacy & Security**, scroll to **Security** and choose **Open Anyway** next to FishMeeting. Authenticate if prompted, then click **Open**. The option is available for one hour after you try to open the app. [See Apple’s illustrated instructions](https://support.apple.com/en-us/102445).

</details>

<details>
<summary>For older, unnotarized builds, if macOS says “FishMeeting is damaged and can’t be opened”</summary>

Download a fresh copy from the official release and reinstall it first. If the message persists, type `shasum -a 256` and a space in Terminal, drag in the DMG and press Return. Compare the result with `SHA256SUMS` from that release. Do not run the command below if the checksum differs or macOS explicitly reports malware.

Only if the checksum matches, you trust this build and you have copied it to Applications, run this line. It checks the app bundle’s signature integrity first and only then removes the download quarantine attribute from FishMeeting.

```sh
codesign --verify --deep --strict /Applications/FishMeeting.app && xattr -d com.apple.quarantine /Applications/FishMeeting.app
```

Open FishMeeting again from Applications. `No such xattr` means the attribute is absent. If verification fails or the app still won’t open, [report the issue](https://github.com/Tauh8/FishMeeting/issues).

</details>

## First use

In Settings, configure Doubao speech recognition and synthesis and choose DeepSeek or any OpenAI-compatible chat endpoint for live updates, questions and minutes. If you already set these up in the Swift app, the Mac app picks them up automatically.

On Mac, meetings and dictionaries live in `~/FishMeeting`. Local voiceprint IDs, names and credentials live in `~/Library/Application Support/FishMeeting`. Windows stores data in `%LOCALAPPDATA%\FishMeeting`. Keep plaintext API keys and settings backups private. Get consent before recording. Cloud services receive the audio, text and optional screenshots needed for the features you enable and may charge for usage.

## Updates and builds

Both apps check for updates at launch and hourly. Windows links to the new ZIP. Mac supports background downloads, beta versions and signed updates via Sparkle 2. See [build instructions](docs/RELEASING.md) for Windows. On Apple silicon with the Xcode command line tools and Rust 1.97.1 installed, run the following commands from the repository root.

```sh
Desktop/package.sh
open build/macos-rust/FishMeeting.app
```

[Desktop source](Desktop) · [Architecture and tests](docs/ARCHITECTURE.md) · [License](LICENSE) · [Third-party notices](Support/ThirdPartyNotices.txt)

FishMeeting builds on [JustSaid](https://github.com/bigbobro/JustSaid-public).
