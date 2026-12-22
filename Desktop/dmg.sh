#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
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
cp "$root/Support/安装说明.txt" Support/
ditto "$app" build/FishMeeting.app
swift "$root/Scripts/dmg-background.swift" build
dmgbuild -s "$root/Scripts/dmg-settings.py" FishMeeting "$name"
hdiutil verify -quiet "$name"
hdiutil attach -readonly -nobrowse -quiet -mountpoint "$work/mount" "$name"
test -L mount/Applications
test -f "mount/安装说明.txt"
codesign --verify --deep --strict mount/FishMeeting.app
cmp "$root/Desktop/Info.plist" mount/FishMeeting.app/Contents/Info.plist
mount/FishMeeting.app/Contents/MacOS/fishmeeting-rust --self-test
hdiutil detach "$work/mount" -quiet
shasum -a 256 "$name" > SHA256SUMS
mv "$name" SHA256SUMS "$out/"
echo "$out/$name"
