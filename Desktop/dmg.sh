#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
mode=${1:-preview}
case "$mode" in
    preview|--distribution|--verify-release) ;;
    *) echo "Usage: $0 [--distribution|--verify-release]" >&2; exit 2 ;;
esac
app="$root/build/macos-rust/FishMeeting.app"
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' Desktop/Info.plist)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?$ ]]
cmp Desktop/Info.plist "$app/Contents/Info.plist"
codesign --verify --deep --strict "$app"
name="FishMeeting-$version-arm64.dmg"
out="$root/build/releases/desktop-v$version"
mkdir -p "$out"
work=$(mktemp -d "$root/build/macos-rust/pack.XXXXXX")
cleanup() {
    if [[ -e "$work/mount/FishMeeting.app" ]]; then
        hdiutil detach "$work/mount" -quiet || return 1
    fi
    rm -rf "$work"
}
trap cleanup EXIT
cd "$work"
mkdir -p build Support mount
ln -s "$root/Support/Brand" Support/Brand
if [[ "$mode" == --verify-release ]]; then
    python3 "$root/Desktop/macos_sign.py" validate dmg
    name="$out/$name"
else
    if [[ "$mode" == --distribution ]]; then
        python3 "$root/Desktop/macos_sign.py" validate app
        cp "$root/Support/安装说明-正式版.txt" Support/安装说明.txt
    else
        cp "$root/Support/安装说明.txt" Support/
    fi
    ditto "$app" build/FishMeeting.app
    swift "$root/Scripts/dmg-background.swift" build "$mode"
    dmgbuild -s "$root/Scripts/dmg-settings.py" FishMeeting "$name"
fi
hdiutil verify -quiet "$name"
hdiutil attach -readonly -nobrowse -quiet -mountpoint "$work/mount" "$name"
test -L mount/Applications
test -f "mount/安装说明.txt"
codesign --verify --deep --strict mount/FishMeeting.app
cmp "$root/Desktop/Info.plist" mount/FishMeeting.app/Contents/Info.plist
if [[ "$mode" == --verify-release ]]; then
    cmp "$root/Support/安装说明-正式版.txt" mount/安装说明.txt
    xcrun stapler validate mount/FishMeeting.app
    spctl --assess --type execute --verbose=2 mount/FishMeeting.app
fi
binary=mount/FishMeeting.app/Contents/MacOS/fishmeeting-rust
if [[ "${GITHUB_EVENT_NAME:-}" == workflow_dispatch && "${VERIFY_EXISTING_BUILD:-}" == true && "$(uname -m)" == x86_64 ]]; then
    # The source run already ran on Apple silicon. The signed probe still needs native verification.
    lipo "$binary" -verify_arch arm64
    echo "Intel signing test only. Run the signed DMG on Apple silicon to confirm startup." >> "$GITHUB_STEP_SUMMARY"
else
    "$binary" --self-test
fi
hdiutil detach "$work/mount" -quiet
if [[ "$mode" != --verify-release ]]; then mv "$name" "$out/"; fi
cd "$out"
# Stapling changes the image bytes. Never publish a pre-notarization checksum.
if [[ "$mode" == --distribution ]]; then
    rm -f SHA256SUMS macos-rust.xml
else
    shasum -a 256 "$(basename "$name")" > SHA256SUMS
fi
echo "$out/$(basename "$name")"
