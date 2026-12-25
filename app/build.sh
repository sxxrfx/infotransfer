#!/bin/sh
# Builds "target/InfoTransfer 2.app". Needs Rust and Apple's Command Line Tools.
set -eu
cd "$(dirname "$0")/.."
app="target/InfoTransfer 2.app"
cargo build --release --bin infotransfer
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$app/Contents/Resources"
swift="swiftc -swift-version 5 -Osize -wmo -gnone -target arm64-apple-macos14.0 -Xlinker -dead_strip"
# The windows are a program of their own. In Helpers macOS gives it 6 MB less to carry than in MacOS.
$swift -module-name InfoTransfer app/*.swift -o "$app/Contents/Helpers/InfoTransfer" &
$swift -module-name Sight app/Block.swift app/sight/main.swift -o "$app/Contents/MacOS/Sight"
wait $!
cp target/release/infotransfer "$app/Contents/MacOS/InfoTransfer"
strip -x "$app/Contents/MacOS/"* "$app/Contents/Helpers/"*
cp app/Info.plist "$app/Contents/Info.plist"
cp NOTICE "$app/Contents/Resources/"
# Four parts of the voice open sooner than one.
split -b 2m -d -a 1 data/voice.bin target/voice.
for file in data/words.bin target/voice.?; do
  compression_tool -encode -a lzfse -i $file -o "$app/Contents/Resources/$(basename $file)"
done
rm target/voice.?
[ -f app/icon.icns ] && cp app/icon.icns "$app/Contents/Resources/"
codesign --force --sign - "$app/Contents/MacOS/Sight" "$app/Contents/Helpers/InfoTransfer"
codesign --force --sign - "$app"
du -sk "$app" | awk '{ printf "%.1f MB\n", $1 * 1024 / 1e6 }'
