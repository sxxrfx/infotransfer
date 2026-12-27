#!/bin/sh
# Builds the window program together with its tests, and runs them hidden: sh tests/windows/run.sh [part of a name]
set -eu
cd "$(dirname "$0")/../.."
mkdir -p target/windows
# In other languages [A-Z] has small letters too, and main.swift would be there twice.
LC_ALL=C
swiftc -swift-version 5 -Onone -target arm64-apple-macos14.0 -module-name InfoTransfer app/[A-Z]*.swift tests/windows/main.swift -o target/windows/tests
exec target/windows/tests "$@"
