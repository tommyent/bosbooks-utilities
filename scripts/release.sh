#!/bin/zsh
# Release build of a Mac app shipped outside the App Store: a Developer ID signature with the hardened runtime,
# a notarized, stapled app inside a notarized, stapled DMG, its checksum, Sparkle's feed and a manifest in
# .build/release.XXXXXX.
# Fails closed: it exits non-zero unless Apple accepts both submissions and Gatekeeper accepts the app and the DMG.
# Needs one "Developer ID Application" identity in the Keychain (DEVELOPER_ID picks one when there are several)
# and a notarytool keychain profile (NOTARY_PROFILE, default "notary").
# usage: scripts/release.sh [--dry-run]   --dry-run builds, signs and checks, and sends nothing to Apple
set -euo pipefail
# An agent shell's umask 077 makes codesign's, stapler's and hdiutil's files private, and the DMG carries that:
# other accounts couldn't open the app. Modes aren't sealed by the signature.
umask 022
cd "$(dirname "$0")/.."

# --- this project: edit this block ---
NAME="BosBooks Utilities"                   # the app and its program; the DMG is BosBooks-Utilities-<version>.dmg
INPUTS=(src ui scripts docs/releases build.rs Cargo.toml Cargo.lock AppIcon.icon LICENSE)   # what a release is built from: all of it must be committed
ENTITLEMENTS=                             # the app's .entitlements file, or empty for none
NEEDS=()                                  # entitlements the app must carry, e.g. (com.apple.security.device.audio-input)
KEY_ACCOUNT=com.tommyent.freshbos-utilities   # the Keychain account of the key that signs updates
REPO=https://github.com/tommyent/bosbooks-utilities
build() {                                 # $1: where the built app must end up
    scripts/bundle.sh "$1"
}
# ---

PROFILE="${NOTARY_PROFILE:-notary}"
fail() { print -u2 -- "release: $1"; exit 1 }
DRY=0
if (( $# )); then
    [[ $# == 1 && "$1" == --dry-run ]] || fail "usage: scripts/release.sh [--dry-run]"
    DRY=1
fi

if [[ -z "${DEVELOPER_ID:-}" ]]; then
    IDS=("${(@f)$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: [^"]*\)"$/\1/p' | sort -u)}")
    (( ${#IDS} == 1 )) && [[ -n "${IDS[1]}" ]] || fail "set DEVELOPER_ID: expected one Developer ID Application identity in the Keychain"
    DEVELOPER_ID="${IDS[1]}"
fi
TEAM="${${DEVELOPER_ID##*\(}%\)}"
if (( ! DRY )); then
    git diff --quiet HEAD -- || fail "commit the tracked changes first: a release is built from a commit"
    [[ -z "$(git status --porcelain -- $INPUTS)" ]] || fail "commit or remove the untracked build inputs first"
    # Before the build, so a profile that doesn't work costs seconds, not a build.
    CHECK="$(xcrun notarytool history --keychain-profile "$PROFILE" 2>&1)" || {
        print -u2 -r -- "$CHECK"
        fail "notarytool can't use the profile $PROFILE (its words are above); the owner saves one with: xcrun notarytool store-credentials $PROFILE"
    }
fi

mkdir -p .build
OUT="$(mktemp -d "$PWD/.build/release.XXXXXX")"
APP="$OUT/$NAME.app"
build "$APP"
PLIST="$APP/Contents/Info.plist"
VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$PLIST")"
BUILD="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$PLIST")"
# The deployment target: the oldest macOS the code builds for, never the newest one the Macs run.
MINOS="$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$PLIST")" || fail "Info.plist has no LSMinimumSystemVersion"
# Sparkle compares CFBundleVersion, not the version people read. 0.2.0 was 2, before there was a feed.
LIVE="$(git show origin/gh-pages:appcast.xml 2>/dev/null | sed -n 's:.*<sparkle\:version>\([0-9]*\)<.*:\1:p' | head -1)" || true
(( BUILD > ${LIVE:-2} )) || fail "CFBundleVersion is $BUILD and must be above the published ${LIVE:-2}"
NOTES="docs/releases/v$VERSION.md"
[[ -s "$NOTES" ]] || fail "write the release notes first: $NOTES"
# An update signed with another key is refused by every installed copy.
[[ "$(tools/sparkle/bin/generate_keys --account "$KEY_ACCOUNT" -p)" == "$(/usr/libexec/PlistBuddy -c 'Print :SUPublicEDKey' "$PLIST")" ]] \
    || fail "SUPublicEDKey in Info.plist is not the public half of the Keychain's $KEY_ACCOUNT key"
# macOS draws an app in the look of the SDK its binary names (none of Liquid Glass below 26), and SwiftPM names
# the deployment target there. The build records the real one before signing: Pulse's scripts/stamp-sdk.sh.
SDK="$(xcrun --show-sdk-version)"
STAMP="$(vtool -show-build "$APP/Contents/MacOS/$NAME")"
print -r -- "$STAMP" | awk -v sdk="$SDK" -v minos="$MINOS" '
    $1 == "sdk" { n++; if ($2 != sdk) bad = 1 }
    $1 == "minos" && $2 != minos { bad = 1 }
    END { exit bad || !n }' \
    || fail "the app's binary should name minos $MINOS (LSMinimumSystemVersion) and sdk $SDK, and has: $(print -r -- "$STAMP" | awk '$1 == "minos" || $1 == "sdk" { printf "%s %s; ", $1, $2 }')"

# Nested code first, deepest first (zsh's od) and without --deep, each keeping its own entitlements
# (Sparkle's Downloader.xpc has some); then the app with its own.
for f in "$APP"/Contents/**/*(NDod); do
    [[ -h "$f" || "$f" == "$APP/Contents/MacOS/$NAME" ]] && continue
    if [[ -d "$f" && "$f" == *.(framework|app|appex|xpc|bundle) ]] || [[ -f "$f" && "$(file -b "$f")" == Mach-O* ]]; then
        codesign -f -s "$DEVELOPER_ID" --options runtime --timestamp --preserve-metadata=entitlements "$f"
    fi
done
ENT=(); [[ -n "$ENTITLEMENTS" ]] && ENT=(--entitlements "$ENTITLEMENTS")
codesign -f -s "$DEVELOPER_ID" --options runtime --timestamp $ENT "$APP"
# The build may copy private modes from sources checked out under umask 077.
chmod -R a+rX "$APP"
readable() { [[ -z "$(find "$APP" ! -type l ! -perm -o+r)" ]] || fail "files in the app other accounts can't read: $(find "$APP" ! -type l ! -perm -o+r)" }
readable

codesign --verify --deep --strict --verbose=2 "$APP"
for f in "$APP" "$APP"/Contents/**/*(.ND); do   # every piece of code: hardened runtime, this team, a secure timestamp
    [[ "$f" == "$APP" || "$(file -b "$f")" == Mach-O* ]] || continue
    INFO="$(codesign -dv "$f" 2>&1)"
    FLAGS="$(print -r -- "$INFO" | grep '^CodeDirectory')"   # flags=0x10000(runtime), or (library-validation,runtime)
    [[ "$FLAGS" == *runtime* && "$INFO" == *"TeamIdentifier=$TEAM"* && "$INFO" == *Timestamp=* ]] \
        || fail "$f: signature lacks the hardened runtime, Team ID $TEAM or a secure timestamp"
    [[ "$(codesign -d --entitlements - --xml "$f" 2>/dev/null)" != *get-task-allow* ]] || fail "$f: has the debug entitlement get-task-allow"
done
APP_ENT="$(codesign -d --entitlements - --xml "$APP" 2>/dev/null)"
# Apple: disable library validation only in an app that hosts plug-ins. If this one does, delete this check on purpose.
[[ "$APP_ENT" != *disable-library-validation* ]] || fail "the app disables library validation"
for e in $NEEDS; do [[ "$APP_ENT" == *"<key>$e</key>"* ]] || fail "the app's signature lacks $e"; done
if (( DRY )); then
    print -r -- "dry run: $APP $VERSION ($BUILD) is signed and checked; nothing was sent to Apple"
    exit 0
fi

NOTARY=()
notarize() {   # $1: the file to submit; returns only when Apple's answer is Accepted
    local name="${1:t}" id notary_status
    xcrun notarytool submit "$1" --keychain-profile "$PROFILE" --wait --output-format json > "$OUT/$name.notary.json" || true
    id="$(plutil -extract id raw "$OUT/$name.notary.json")" || fail "no submission id; see $OUT/$name.notary.json"
    notary_status="$(plutil -extract status raw "$OUT/$name.notary.json")"
    xcrun notarytool log "$id" --keychain-profile "$PROFILE" "$OUT/$name.notary-log.json" || true
    print -r -- "notarization of $name: $notary_status ($id)"
    [[ "$notary_status" == Accepted ]] || fail "notarization of $name: $notary_status; the reasons are in $OUT/$name.notary-log.json"
    NOTARY+=("$name $id")
}
gatekeeper() {   # $@: spctl arguments; Gatekeeper must accept the item as notarized Developer ID
    local verdict
    verdict="$(spctl --assess -vvv "$@" 2>&1)" || fail "Gatekeeper rejected: $verdict"
    print -r -- "$verdict"
    [[ "$verdict" == *"source=Notarized Developer ID"* ]] || fail "not accepted as notarized: $verdict"
}

ditto -c -k --keepParent "$APP" "$OUT/$NAME.zip"
notarize "$OUT/$NAME.zip"
xcrun stapler staple "$APP"
xcrun stapler validate "$APP"
readable   # the ticket, Contents/CodeResources, is written by the staple
gatekeeper --type execute "$APP"

DMG="$OUT/${NAME// /-}-$VERSION.dmg"
mkdir "$OUT/dmg"
ditto "$APP" "$OUT/dmg/$NAME.app"
ln -s /Applications "$OUT/dmg/Applications"
# shortcut: macOS 27.3's hdiutil calls `create -volname -format` deprecated (use `diskutil image create`) but still makes it; switch when it stops.
hdiutil create -volname "$NAME $VERSION" -srcfolder "$OUT/dmg" -format UDZO -o "$DMG"
codesign -s "$DEVELOPER_ID" --timestamp "$DMG"
notarize "$DMG"
xcrun stapler staple "$DMG"
xcrun stapler validate "$DMG"
gatekeeper --type open --context context:primary-signature "$DMG"

(cd "$OUT" && shasum -a 256 "${DMG:t}" > "${DMG:t}.sha256")

# Sparkle's feed. It goes to the gh-pages branch once the DMG is on its release.
mkdir "$OUT/feed"
cp "$DMG" "$OUT/feed/"
sed '/^## /,$d' "$NOTES" > "$OUT/feed/${DMG:t:r}.md"   # what's new, without how to install
tools/sparkle/bin/generate_appcast --account "$KEY_ACCOUNT" --maximum-deltas 0 --embed-release-notes \
    --download-url-prefix "$REPO/releases/download/v$VERSION/" --link "$REPO" "$OUT/feed"
APPCAST="$(<"$OUT/feed/appcast.xml")"
for want in "<sparkle:version>$BUILD</sparkle:version>" "<sparkle:shortVersionString>$VERSION</sparkle:shortVersionString>" \
    "<sparkle:minimumSystemVersion>$MINOS</sparkle:minimumSystemVersion>" "url=\"$REPO/releases/download/v$VERSION/${DMG:t}\"" \
    "length=\"$(stat -f %z "$DMG")\"" "sparkle:edSignature=" "<description"; do
    [[ "$APPCAST" == *"$want"* ]] || fail "the feed lacks $want"
done
{
    print -r -- "version: $VERSION ($BUILD)"
    print -r -- "commit: $(git rev-parse HEAD)"
    print -r -- "sha256: $(cut -d' ' -f1 "$DMG.sha256")  ${DMG:t}"
    print -r -- "feed: $OUT/feed/appcast.xml"
    print -r -- "minimum macOS: $MINOS, SDK $SDK"
    print -r -- "architectures: $(lipo -archs "$APP/Contents/MacOS/$NAME")"
    print -r -- "identity: $DEVELOPER_ID"
    print -r -- "notary: ${(j:, :)NOTARY}"
    print -r -- "built on: macOS $(sw_vers -productVersion), $(xcodebuild -version | tr '\n' ' ')"
} > "$OUT/manifest.txt"
cat "$OUT/manifest.txt"
print -r -- "Verified release: $DMG"
