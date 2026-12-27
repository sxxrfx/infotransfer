#!/bin/sh
# Builds "target/InfoTransfer 2.app" as users get it. Needs Rust and Apple's Command Line Tools.
# `sh app/build.sh quick` builds "target/quick/InfoTransfer 2.app" for the tests: not optimised, and only what changed.
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" = quick ]; then
  app="target/quick/InfoTransfer 2.app" core=target/debug/infotransfer
  cargo="cargo build" swift="swiftc -Onone"
else
  app="target/InfoTransfer 2.app" core=target/release/infotransfer
  cargo="cargo build --release" swift="swiftc -Osize -wmo -gnone -Xlinker -dead_strip"
  rm -rf "$app"
fi
swift="$swift -swift-version 5 -target arm64-apple-macos14.0"
in="$app/Contents" parts="target/parts"
mkdir -p "$in/MacOS" "$in/Helpers" "$in/Resources" "$parts"

# Whether a file is there and newer than all that it is made of.
fresh() { made=$1; shift; [ -e "$made" ] && [ -z "$(find "$@" -newer "$made")" ]; }

# The windows are a program of their own. In Helpers macOS gives it 6 MB less to carry than in MacOS.
fresh "$in/Helpers/InfoTransfer" app/*.swift || $swift -module-name InfoTransfer app/*.swift -o "$in/Helpers/InfoTransfer" &
window=$!
fresh "$in/MacOS/Sight" app/Block.swift app/sight/main.swift || $swift -module-name Sight app/Block.swift app/sight/main.swift -o "$in/MacOS/Sight" &
sight=$!
# Four parts of the voice open sooner than one.
if ! fresh "$parts/words.bin" data; then
  split -b 2m -d -a 1 data/voice.bin "$parts/raw."
  for file in "$parts"/raw.?; do compression_tool -encode -a lzfse -i "$file" -o "$parts/voice${file#"$parts/raw"}"; done
  rm "$parts"/raw.?
  compression_tool -encode -a lzfse -i data/words.bin -o "$parts/words.bin"
fi
$cargo --bin infotransfer
wait $window
wait $sight

# The program is signed last of all.
fresh "$in/MacOS/InfoTransfer" "$in/MacOS/Sight" "$in/Helpers" "$core" "$parts" app/Info.plist NOTICE app/build.sh && exit
cp "$parts"/* NOTICE "$in/Resources/"
[ -f app/icon.icns ] && cp app/icon.icns "$in/Resources/"
cp app/Info.plist "$in/Info.plist"
# A program that runs from the old file goes on with it.
rm -f "$in/MacOS/InfoTransfer"
cp "$core" "$in/MacOS/InfoTransfer"
[ "${1:-}" = quick ] || strip -x "$in/MacOS/"* "$in/Helpers/"*
codesign --force --sign - "$in/MacOS/Sight" "$in/Helpers/InfoTransfer"
codesign --force --sign - "$app"
du -sk "$app" | awk '{ printf "%.1f MB\n", $1 * 1024 / 1e6 }'
