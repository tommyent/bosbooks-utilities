#!/bin/sh
# Builds dist/Freshbos Updater.app. Quit a copy opened from dist first.
set -eu
cd "$(dirname "$0")/.."
sh scripts/fetch-tools.sh
cargo build --release
app="dist/Freshbos Updater.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources/tools"
rsync -a --delete tools/app/ "$app/Resources/tools/"
cp scripts/Info.plist "$app/Info.plist"
cp "$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/release/freshbos-updater" "$app/MacOS/freshbos-updater"
codesign --force --sign - "dist/Freshbos Updater.app"
echo "Built $PWD/dist/Freshbos Updater.app"
