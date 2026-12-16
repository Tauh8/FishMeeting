#!/bin/bash
# Apple Silicon build with an ad-hoc code signature. Sparkle signs the final DMG separately.
set -euo pipefail
cd "$(dirname "$0")/.."
mode="${1:-release}"
case "$mode" in debug|release) ;; *) echo 'usage: Scripts/package-companion.sh [debug|release]' >&2; exit 2 ;; esac
if [[ "${SKIP_BUILD:-0}" != 1 ]]; then
  swift build --product FishMeeting -c "$mode" -j 6
fi
bin="${COMPANION_BIN_DIR:-$PWD/.build/arm64-apple-macosx/$mode}"
mkdir -p build
stage="$(mktemp -d "$PWD/build/companion.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
app="$stage/FishMeeting.app"
dest="$PWD/build/FishMeeting.app"
if [[ "$mode" == debug ]]; then dest="$PWD/build/FishMeeting-调试.app"; fi
contents="$app/Contents"
mkdir -p "$contents"/{MacOS,Resources,Frameworks} "$stage/Companion.iconset"
cp Support/PreviousRelease.plist "$contents/Resources/"
bash Scripts/bundle-speaker-model.sh "$contents/Resources"
cp Support/MeetingCompanion-Info.plist "$contents/Info.plist"
cp "$bin/FishMeeting" "$contents/MacOS/FishMeeting"
cp Support/Brand/FishMeeting.png "$contents/Resources/FishMeetingMark.png"
cp -R Support/ProviderLogos Support/LocalModelAssets.json Support/ThirdPartyLicenses Support/ThirdPartyNotices.txt LICENSE "$contents/Resources/"
swift Scripts/companion-icon.swift "$stage/Companion.iconset"
iconutil -c icns "$stage/Companion.iconset" -o "$contents/Resources/FishMeeting.icns"
nativeFramework="$(plutil -extract transcribeFramework raw Dependencies/NativeSpeech/Artifacts.plist)"
for name in Sparkle "$nativeFramework"; do
  ditto "$bin/$name.framework" "$contents/Frameworks/$name.framework"
done
plutil -lint "$contents/Info.plist"
[[ -x "$contents/MacOS/$(plutil -extract CFBundleExecutable raw "$contents/Info.plist")" ]]
[[ -s "$contents/Resources/$(plutil -extract CFBundleIconFile raw "$contents/Info.plist")" ]]
[[ -s "$contents/Resources/FishMeetingMark.png" ]]
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict "$app"
if [[ -e "$dest" ]]; then
  installed="$(plutil -extract CFBundleIdentifier raw "$dest/Contents/Info.plist")"
  [[ "$installed" == "local.fishmeeting.meeting-companion" || "$installed" == "$(plutil -extract bundleID raw Support/PreviousRelease.plist)" ]]
  mv "$dest" "$stage/previous.app"
fi
if ! mv "$app" "$dest"; then
  if [[ -d "$stage/previous.app" ]]; then mv "$stage/previous.app" "$dest"; fi
  exit 1
fi
echo "$dest"
