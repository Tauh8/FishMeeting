#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=15.0
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.97.1}"
export PATH="$HOME/.cargo/bin:$PATH"
name=fishmeeting-rust
bundle="$PWD/../build/macos-rust/FishMeeting.app"
[[ "$(uname -m)" == arm64 ]] || { echo "Run on Apple silicon"; exit 1; }
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' Info.plist)
[[ "$version" == "$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)" ]]
[[ -z "${RELEASE_TAG:-}" || "$RELEASE_TAG" == "desktop-v$version" ]]
mkdir -p target/assets
. ./prepare-sparkle.sh
framework="$sparkle/Sparkle.xcframework/macos-arm64_x86_64/Sparkle.framework"
codesign --verify --deep --strict "$framework"
cargo test --locked --release
cargo build --locked --release
stage=$(mktemp -d "$PWD/target/pack.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/FishMeeting.app"
c="$app/Contents"
mkdir -p "$c"/{MacOS,Frameworks,Resources}
cp Info.plist "$c/"
ditto "$framework" "$c/Frameworks/Sparkle.framework"
cp "$sparkle/LICENSE" "$c/Resources/Sparkle-LICENSE"
cp "target/release/fishmeeting" "$c/MacOS/$name"
cp assets/icons/LICENSE "$c/Resources/Lucide-LICENSE.txt"
cp ../LICENSE ../Support/ThirdPartyNotices.txt "$c/Resources/"
mkdir -p "$c/Resources/ThirdPartyLicenses"
cp ../Support/ThirdPartyLicenses/{LobeHub-Icons,rusty-s3}-LICENSE.txt "$c/Resources/ThirdPartyLicenses/"
# Original artwork has separately rendered small icons and a full-size Retina mark.
cp ../Support/Brand/FishMeeting.icns "$c/Resources/FishMeeting.icns"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
"$c/MacOS/$name" --self-test
mkdir -p "$(dirname "$bundle")"
if [[ -d "$bundle" ]]; then mv "$bundle" "$stage/old.app"; fi
mv "$app" "$bundle" || { mv "$stage/old.app" "$bundle"; exit 1; }
echo "$bundle"
