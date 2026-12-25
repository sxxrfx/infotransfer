#!/bin/sh
# Builds "target/InfoTransfer 2.app". Needs Rust and Apple's Command Line Tools.
set -eu
cd "$(dirname "$0")/.."
app="target/InfoTransfer 2.app"
cargo build --release --lib
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
swift="swiftc -swift-version 5 -Osize -wmo -gnone -target arm64-apple-macos14.0 -Xlinker -dead_strip"
$swift -module-name InfoTransfer -import-objc-header app/core.h app/*.swift target/release/libinfotransfer.a \
  -framework AudioToolbox -framework CoreAudio -framework Accelerate -lcompression -o "$app/Contents/MacOS/InfoTransfer" &
$swift -module-name Sight app/Block.swift app/sight/main.swift -o "$app/Contents/MacOS/Sight"
wait $!
strip -x "$app/Contents/MacOS/"*
cp app/Info.plist "$app/Contents/Info.plist"
cp NOTICE "$app/Contents/Resources/"
for file in voice words; do
  compression_tool -encode -a lzfse -i data/$file.bin -o "$app/Contents/Resources/$file.bin"
done
[ -f app/icon.icns ] && cp app/icon.icns "$app/Contents/Resources/"
codesign --force --sign - "$app/Contents/MacOS/Sight"
codesign --force --sign - "$app"
du -sk "$app" | awk '{ printf "%.1f MB\n", $1 * 1024 / 1e6 }'
