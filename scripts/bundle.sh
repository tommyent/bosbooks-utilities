#!/bin/sh
# bundle.sh [<app>]: builds the app, dist/BosBooks Utilities.app by default. Quit a copy opened from there first.
set -eu
cd "$(dirname "$0")/.."
sh scripts/fetch-tools.sh
out="${1:-$PWD/dist/BosBooks Utilities.app}"
app="$out/Contents"
# The oldest macOS that the included Node runs on.
MACOSX_DEPLOYMENT_TARGET=$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' scripts/Info.plist)
export MACOSX_DEPLOYMENT_TARGET
cargo build --release
mkdir -p "$app/MacOS" "$app/Resources/tools" "$app/Frameworks"
rsync -a --delete tools/app/ "$app/Resources/tools/"
# Node's own signature allows debuggers to attach, which Apple doesn't notarize.
codesign --force --sign - --options runtime --entitlements scripts/Node.entitlements "$app/Resources/tools/node/bin/node"
# Only sandboxed apps need its XPC services.
rsync -a --delete --delete-excluded --exclude XPCServices tools/sparkle/Sparkle.framework "$app/Frameworks/"
codesign --force --sign - "$app/Frameworks/Sparkle.framework"
cp LICENSE "$app/Resources/LICENSE.txt"
cp tools/sparkle/LICENSE "$app/Resources/SPARKLE-LICENSE.txt"
python3 -I scripts/libraries.py > "$app/Resources/LIBRARIES.txt"
cp scripts/Info.plist "$app/Info.plist"
# Absolute paths: actool can resolve a relative one against another folder.
icon=$(mktemp -d)
xcrun actool "$PWD/AppIcon.icon" --compile "$app/Resources" --platform macosx --app-icon AppIcon \
    --minimum-deployment-target "$MACOSX_DEPLOYMENT_TARGET" --standalone-icon-behavior all \
    --output-partial-info-plist "$icon/icon.plist" --warnings --errors
/usr/libexec/PlistBuddy -c "Merge $icon/icon.plist" "$app/Info.plist"
cp "$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/release/bosbooks-utilities" "$app/MacOS/BosBooks Utilities"
codesign --force --sign - "$out"
echo "Built $out"
