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
model=../.build/speaker-model/redimnet2_plus_fp32.onnx
runtime=../.build/artifacts/onnxruntime-libs/OnnxruntimeMacOSShared/onnxruntime.xcframework/macos-arm64_x86_64/onnxruntime.framework/onnxruntime
mkdir -p target/assets
verified_asset() {
    local url="$1" path="$2" hash="$3"
    if [[ ! -f "$path" ]]; then
        curl --fail --location --retry 3 --max-time 300 --output "$path.part" "$url"
        echo "$hash  $path.part" | shasum -a 256 -c -
        mv "$path.part" "$path"
    fi
    echo "$hash  $path" | shasum -a 256 -c -
}
if [[ ! -f "$model" ]]; then model=target/assets/redimnet2_plus_fp32.onnx; fi
verified_asset "https://huggingface.co/suprim/redimnet2-plus-onnx/resolve/9a2023b6956223baf85591b2db7ee62ae63c3603/speaker/redimnet2_plus_fp32.onnx" \
    "$model" 567e20568262b39b1d78fb34d0b783759ce33a8033fb6fdc0436a6bd315e17ec
if [[ ! -f "$runtime" ]]; then
    verified_asset "https://github.com/csukuangfj/onnxruntime-libs/releases/download/v1.28.2/onnxruntime-macos-shared-xcframework-1.28.2.xcframework.zip" \
        target/assets/onnxruntime.zip 99a47f4d3e24a2f6e9ab1231692e96093297dd5d8e7f47c86ed4efc9554438d7
    unzip -oq target/assets/onnxruntime.zip -d target/assets
    runtime=$(find target/assets -type f -path "*/macos-arm64_x86_64/onnxruntime.framework/Versions/A/onnxruntime" -print -quit)
fi
echo "9a66b369e4d1ff1a91b5d106b754858077095da4c6a6e8fe0bdfdbf01e454db8  $runtime" | shasum -a 256 -c -
sparkle=target/assets/Sparkle
verified_asset "https://github.com/sparkle-project/Sparkle/releases/download/2.10.0/Sparkle-for-Swift-Package-Manager.zip" \
    target/assets/Sparkle.zip 17e28312b8e18ab7cdbbe09a6fb28cc55a5479ec6c371dbc07cdecd2a14fd959
mkdir -p "$sparkle"
ditto -x -k target/assets/Sparkle.zip "$sparkle"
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
cp "$model" ../LICENSE ../Support/ThirdPartyNotices.txt "$c/Resources/"
cp -R ../Support/ThirdPartyLicenses "$c/Resources/"
mkdir "$stage/FishMeeting.iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" ../Support/Brand/FishMeeting-Icon.png --out "$stage/FishMeeting.iconset/icon_${size}x$size.png" >/dev/null
    sips -z "$((size*2))" "$((size*2))" ../Support/Brand/FishMeeting-Icon.png --out "$stage/FishMeeting.iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$stage/FishMeeting.iconset" -o "$c/Resources/FishMeeting.icns"
lib="$c/Frameworks/libonnxruntime.dylib"
lipo -thin "$(uname -m)" "$runtime" -output "$lib"
# ORT is loaded by absolute path. Keep the original Mach-O load commands intact.
codesign --force --sign - "$lib"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
"$c/MacOS/$name" --self-test
mkdir -p "$(dirname "$bundle")"
if [[ -d "$bundle" ]]; then mv "$bundle" "$stage/old.app"; fi
mv "$app" "$bundle" || { mv "$stage/old.app" "$bundle"; exit 1; }
echo "$bundle"
